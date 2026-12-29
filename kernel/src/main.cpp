#include "exact.h"
#include "process.h"
#include "reader.h"
#include "send.h"

#include <BRepBndLib.hxx>
#include <BRepTools.hxx>
#include <BRep_Builder.hxx>
#include <BRep_Tool.hxx>
#include <BinTools.hxx>
#include <Bnd_Box.hxx>
#include <Message.hxx>
#include <Message_Messenger.hxx>
#include <ShapeAlgo.hxx>
#include <ShapeProcess_OperLibrary.hxx>
#include <Standard_Version.hxx>
#include <TopExp_Explorer.hxx>
#include <TopoDS.hxx>
#include <TopoDS_Compound.hxx>

#include <algorithm>
#include <cerrno>
#include <chrono>
#include <cmath>
#include <cstdio>
#include <cstring>
#include <fstream>
#include <iostream>
#include <stdexcept>
#include <string>
#include <thread>

#include <mimalloc.h>

#include <fcntl.h>
#include <io.h>
#include <new.h>
#include <windows.h>

namespace {

using Clock = std::chrono::steady_clock;

double ms_since(Clock::time_point start) {
  return std::chrono::duration<double, std::milli>(Clock::now() - start).count();
}

struct Options {
  std::filesystem::path file, exact;
  bool send = false;    // write records to stdout, instead of one line of numbers at the end
  bool preview = false; // send quick versions first
  Repair repair = Repair::light;
  int threads = std::max(1, int(std::thread::hardware_concurrency()));
  double coarse = 0.005, fine = 0.0005; // allowed error, as a fraction of the model's diagonal
};

Options parse(int argc, wchar_t** argv) {
  Options options;
  options.send = std::wstring(argv[1]) == L"load";
  options.file = argv[2];
  for (int i = 3; i < argc; i++) {
    const std::wstring key = argv[i];
    if (key == L"--preview") {
      options.preview = true;
      continue;
    }
    if (++i >= argc) throw std::runtime_error("an option has no value");
    const std::wstring value = argv[i];
    if (key == L"--repair" && value == L"light") options.repair = Repair::light;
    else if (key == L"--repair" && value == L"full") options.repair = Repair::full;
    else if (key == L"--threads") options.threads = std::clamp(std::stoi(value), 1, 256);
    else if (key == L"--coarse") options.coarse = std::stod(value);
    else if (key == L"--fine") options.fine = std::stod(value);
    else if (key == L"--exact") options.exact = value;
    else throw std::runtime_error("unknown option");
  }
  return options;
}

double diagonal_of(const Model& model, const std::vector<Bnd_Box>& boxes) {
  Bnd_Box all;
  for (const Node& node : model.nodes)
    if (node.body >= 0 && !boxes[node.body].IsVoid()) all.Add(boxes[node.body].Transformed(node.world));
  return all.IsVoid() ? 0 : std::sqrt(all.SquareExtent());
}

// From corner points, because surfaces have no believable size before repair. Shapes without corners, such as a
// torus, fall back to the size of their edges.
double diagonal(const Model& model) {
  std::vector<Bnd_Box> corners(model.bodies.size()), edges(model.bodies.size());
  for (size_t i = 0; i < corners.size(); i++) {
    for (TopExp_Explorer it(model.bodies[i].shape, TopAbs_VERTEX); it.More(); it.Next())
      corners[i].Add(BRep_Tool::Pnt(TopoDS::Vertex(it.Current())));
    for (TopExp_Explorer it(model.bodies[i].shape, TopAbs_EDGE); it.More(); it.Next())
      if (BRep_Tool::IsGeometric(TopoDS::Edge(it.Current()))) attempt([&] { BRepBndLib::Add(it.Current(), edges[i], false); });
  }
  for (size_t i = 0; i < corners.size(); i++)
    for (TopExp_Explorer it(model.bodies[i].shape, TopAbs_FACE); it.More(); it.Next()) {
      const TopoDS_Face face = TopoDS::Face(it.Current());
      if (triangles_only(face)) BRepBndLib::Add(face, edges[i], true);
    }
  const double by_corners = diagonal_of(model, corners), by_edges = diagonal_of(model, edges);
  const double size = by_corners > 1e-6 && by_corners > 0.1 * by_edges ? by_corners : by_edges;
  if (size <= 0 || !std::isfinite(size)) throw std::runtime_error("the model has no size");
  return size;
}

int run(const Options& options) {
  const auto began = Clock::now();
  Model model = read_step(options.file);
  const auto emit = [&](Record kind, const std::vector<char>& payload) { if (options.send) send(kind, payload); };
  emit(Record::structure, structure_json(model));

  ShapeAlgo::Init(); // OCCT fills global tables on first use, which is not thread-safe
  ShapeProcess_OperLibrary::Init();
  auto groups = independent_groups(model.bodies);
  // Hidden bodies come last, and at once in the fine version. Nobody is waiting for them.
  std::vector<bool> seen(model.bodies.size());
  for (const Node& node : model.nodes)
    if (node.body >= 0 && !node.hidden) seen[node.body] = true;
  const auto hidden = std::stable_partition(groups.begin(), groups.end(), [&](const auto& g) { return std::any_of(g.begin(), g.end(), [&](int i) { return seen[i]; }); });
  const int every = int(groups.size()), shown = options.preview ? int(hidden - groups.begin()) : every;
  const double size = diagonal(model);
  const bool inside = every < options.threads; // few bodies: thread inside each one
  const auto each_body = [&](int count, const auto& work) {
    parallel_for(count, inside ? 1 : options.threads, [&](int g) {
      for (int i : groups[g]) work(i, model.bodies[i]);
    });
  };

  double preview_ms = 0;
  // Repairing one body takes about as long as previewing it, so a preview only helps when bodies have to queue.
  if (options.preview && shown > options.threads) {
    each_body(shown, [&](int i, Body& body) {
      quick_mesh(body, options.coarse * size, inside);
      emit(Record::body, pack(i, body, Stage::preview));
      BRepTools::Clean(body.shape);
    });
    preview_ms = ms_since(began);
  }

  // The result must not depend on whether there was a preview, or face IDs would differ between the app and the CLI.
  std::vector<MeshCount> counts(model.bodies.size());
  const auto finish = [&](int i, Body& body) {
    counts[i] = mesh(body, options.fine * size, inside);
    if (counts[i].failed_faces > body.lost_faces && options.repair == Repair::light) {
      Body again = body;
      repair(again, Repair::full);
      if (const MeshCount count = mesh(again, options.fine * size, inside); count.failed_faces < counts[i].failed_faces) {
        body = std::move(again);
        counts[i] = count;
      }
    }
    body.box = exact_box(body);
    emit(Record::body, pack(i, body, Stage::fine));
  };
  std::vector<char> repaired(model.bodies.size()); // not bool, because threads write to it side by side
  each_body(shown, [&](int i, Body& body) {
    repair(body, options.repair);
    repaired[i] = true;
    if (!options.preview) return finish(i, body);
    mesh(body, options.coarse * size, inside);
    emit(Record::body, pack(i, body, Stage::coarse));
    BRepTools::Clean(body.shape);
  });
  const double repaired_ms = ms_since(began);
  if (options.preview)
    each_body(every, [&](int i, Body& body) {
      if (!repaired[i]) repair(body, options.repair);
      finish(i, body);
    });

  const Bnd_Box box = exact_box(model);
  if (box.IsVoid()) throw std::runtime_error("nothing in the file could be turned into a mesh");
  const auto placed = std::count_if(model.nodes.begin(), model.nodes.end(), [](const Node& n) { return n.body >= 0; });
  MeshCount total{model.lost_faces, model.lost_faces, 0};
  for (const auto& count : counts) {
    total.faces += count.faces;
    total.failed_faces += count.failed_faces;
    total.triangles += count.triangles;
  }
  const gp_Pnt low = box.CornerMin(), high = box.CornerMax();
  char line[1024];
  std::snprintf(line, sizeof line,
                "{\"parse_ms\":%.1f,\"build_ms\":%.1f,\"preview_ms\":%.1f,\"first_image_ms\":%.1f,\"total_ms\":%.1f,"
                "\"bodies\":%d,\"unique_bodies\":%d,\"faces\":%d,\"failed_faces\":%d,\"triangles\":%d,\"missing_parts\":%d,\"unplaced_parts\":%d,"
                "\"envelope\":[[%.17g,%.17g,%.17g],[%.17g,%.17g,%.17g]]}",
                model.parse_ms, model.build_ms, preview_ms, repaired_ms, ms_since(began), int(placed), int(model.bodies.size()),
                total.faces, total.failed_faces, total.triangles, model.missing_parts, model.unplaced_parts, low.X(), low.Y(), low.Z(), high.X(), high.Y(), high.Z());
  if (!options.exact.empty()) {
    TopoDS_Compound all;
    BRep_Builder().MakeCompound(all);
    for (const Body& body : model.bodies) BRep_Builder().Add(all, body.shape);
    std::ofstream file(options.exact, std::ios::binary);
    const bool written = attempt([&] { BinTools::Write(all, file, false, false, BinTools_FormatVersion_CURRENT); });
    file.close();
    std::error_code ignored;
    if (!written || !file) std::filesystem::remove(options.exact, ignored); // a full disk. The model can still be shown
  }
  emit(Record::done, {line, line + std::strlen(line)});
  if (!options.send) std::puts(line);
  return 0;
}

// Cleaning up is no way out without memory: giving some back can need some, and then Windows' heap waits for itself
// forever. Who started us knows our limit, and says what happened.
int out_of_memory(size_t) {
  TerminateProcess(GetCurrentProcess(), 2);
  return 0;
}

} // namespace

// Exit codes: 0 done, 1 wrong usage, 2 the file cannot be shown.
int wmain(int argc, wchar_t** argv) {
  _set_new_handler(out_of_memory);
  _set_new_mode(1); // for malloc too, which OCCT uses
  mi_register_error([](int error, void*) { if (error == ENOMEM) out_of_memory(0); }, nullptr); // mimalloc ignores the two above
  SetErrorMode(SEM_FAILCRITICALERRORS | SEM_NOGPFAULTERRORBOX); // a crash must end the process, not open a dialog
  Message::DefaultMessenger()->ChangePrinters().Clear(); // OCCT would write to stdout, in both of these ways
  std::cout.rdbuf(nullptr);
  _setmode(_fileno(stdout), _O_BINARY);
  const bool measure = argc == 6 && std::wstring(argv[1]) == L"measure";
  const bool mass = argc == 3 && std::wstring(argv[1]) == L"mass";
  const bool section = argc >= 4 && std::wstring(argv[1]) == L"section";
  if (!measure && !mass && !section && (argc < 3 || (std::wstring(argv[1]) != L"load" && std::wstring(argv[1]) != L"bench"))) {
    // The version has to be in this program: its bytes are part of the key of the cache, and OCCT is in DLLs beside it.
    std::fputs("SkimViewer's kernel with OCCT " OCC_VERSION_COMPLETE "\n"
               "usage: load|bench FILE [--preview] [--exact OUT] [--repair light|full] [--threads N] [--coarse X] [--fine X]\n"
               "       measure EXACT ITEM ITEM PLACE\n"
               "       mass EXACT\n"
               "       section EXACT CUT...\n", stderr);
    return 1;
  }
  try {
    if (measure || mass) {
      const std::string found = mass ? masses(argv[2]) : distance(argv[2], argv[3], argv[4], argv[5]);
      send(Record::done, {found.begin(), found.end()});
      return 0;
    }
    if (section) {
      outlines(argv[2], {argv + 3, argv + argc});
      send(Record::done, {});
      return 0;
    }
    return run(parse(argc, argv));
  } catch (const std::exception& e) {
    std::fprintf(stderr, "error: %s\n", e.what());
    return 2;
  }
}
