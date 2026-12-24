#include "process.h"
#include "reader.h"

#include <BRepBndLib.hxx>
#include <Bnd_Box.hxx>
#include <Message.hxx>
#include <Message_Messenger.hxx>
#include <ShapeAlgo.hxx>
#include <ShapeProcess_OperLibrary.hxx>

#include <algorithm>
#include <chrono>
#include <cstdio>
#include <numeric>
#include <stdexcept>
#include <string>

#include <windows.h>

namespace {

using Clock = std::chrono::steady_clock;

double ms_since(Clock::time_point start) {
  return std::chrono::duration<double, std::milli>(Clock::now() - start).count();
}

struct Options {
  std::filesystem::path file;
  Repair repair = Repair::light;
  int threads = 1;
  double deflection = 0.005; // fraction of the model's diagonal
  bool envelope = false;     // exact, and can take minutes on freeform models
};

Options parse(int argc, wchar_t** argv) {
  Options options;
  options.file = argv[2];
  for (int i = 3; i + 1 < argc; i += 2) {
    const std::wstring key = argv[i], value = argv[i + 1];
    if (key == L"--repair" && value == L"off") options.repair = Repair::off;
    else if (key == L"--repair" && value == L"light") options.repair = Repair::light;
    else if (key == L"--repair" && value == L"full") options.repair = Repair::full;
    else if (key == L"--threads") options.threads = std::clamp(std::stoi(value), 1, 256);
    else if (key == L"--deflection") options.deflection = std::stod(value);
    else if (key == L"--envelope") options.envelope = value == L"exact";
    else throw std::runtime_error("unknown option");
  }
  return options;
}

// Loose but quick: control points and curve poles, not the trimmed surface.
double diagonal(const Model& model) {
  std::vector<Bnd_Box> boxes(model.bodies.size());
  for (size_t i = 0; i < boxes.size(); i++) BRepBndLib::Add(model.bodies[i].shape, boxes[i], false);
  Bnd_Box all;
  for (const Node& node : model.nodes)
    if (node.body >= 0 && !boxes[node.body].IsVoid()) all.Add(boxes[node.body].Transformed(node.world));
  if (all.IsVoid()) throw std::runtime_error("the model has no size");
  return all.CornerMin().Distance(all.CornerMax());
}

int bench(const Options& options) {
  Model model = read_step(options.file);
  const int bodies = int(model.bodies.size());

  ShapeAlgo::Init(); // OCCT fills global tables on first use, which is not thread-safe
  ShapeProcess_OperLibrary::Init();
  auto start = Clock::now();
  const auto groups = independent_groups(model.bodies);
  parallel_for(int(groups.size()), options.threads, [&](int g) {
    for (int i : groups[g]) repair(model.bodies[i], options.repair);
  });
  const double repair_ms = ms_since(start);

  start = Clock::now();
  const double deflection = options.deflection * diagonal(model);
  std::vector<MeshCount> counts(bodies);
  // Few bodies: thread inside each one. Many: one thread per body.
  const bool inside = options.threads > 1 && int(groups.size()) < options.threads;
  parallel_for(int(groups.size()), inside ? 1 : options.threads, [&](int g) {
    for (int i : groups[g]) counts[i] = mesh(model.bodies[i], deflection, inside);
  });
  const double mesh_ms = ms_since(start);

  MeshCount total;
  for (const auto& count : counts) {
    total.faces += count.faces;
    total.failed_faces += count.failed_faces;
    total.triangles += count.triangles;
  }
  const auto instances = std::count_if(model.nodes.begin(), model.nodes.end(), [](const Node& n) { return n.body >= 0; });
  std::printf("{\"parse_ms\":%.1f,\"build_ms\":%.1f,\"repair_ms\":%.1f,\"mesh_ms\":%.1f,\"first_image_ms\":%.1f,"
              "\"bodies\":%d,\"unique_bodies\":%d,\"faces\":%d,\"failed_faces\":%d,\"triangles\":%d,\"missing_parts\":%d",
              model.parse_ms, model.build_ms, repair_ms, mesh_ms, model.parse_ms + model.build_ms + repair_ms + mesh_ms,
              int(instances), bodies, total.faces, total.failed_faces, total.triangles, model.missing_parts);
  if (options.envelope) {
    Bnd_Box box;
    for (const Node& node : model.nodes)
      if (node.body >= 0) BRepBndLib::AddOptimal(model.bodies[node.body].shape.Moved(node.world), box, false, false);
    const gp_Pnt low = box.CornerMin(), high = box.CornerMax();
    std::printf(",\"envelope_mm\":[%.9g,%.9g,%.9g]", high.X() - low.X(), high.Y() - low.Y(), high.Z() - low.Z());
  }
  std::puts("}");
  return 0;
}

} // namespace

// Exit codes: 0 done, 1 wrong usage, 2 the file cannot be shown.
int wmain(int argc, wchar_t** argv) {
  SetErrorMode(SEM_FAILCRITICALERRORS | SEM_NOGPFAULTERRORBOX); // a crash must end the process, not open a dialog
  Message::DefaultMessenger()->ChangePrinters().Clear();        // OCCT would write to stdout
  if (argc < 3 || std::wstring(argv[1]) != L"bench") {
    std::fputs("usage: bench FILE [--repair off|light|full] [--threads N] [--deflection FRACTION]\n", stderr);
    return 1;
  }
  try {
    return bench(parse(argc, argv));
  } catch (const std::exception& e) {
    std::fprintf(stderr, "error: %s\n", e.what());
    return 2;
  }
}
