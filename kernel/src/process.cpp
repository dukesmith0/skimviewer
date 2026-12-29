#include "process.h"

#include <BRepBndLib.hxx>
#include <BRepMesh_IncrementalMesh.hxx>
#include <BRepTools.hxx>
#include <BRep_Builder.hxx>
#include <BRep_Tool.hxx>
#include <Bnd_Box.hxx>
#include <NCollection_IndexedMap.hxx>
#include <Poly_Triangulation.hxx>
#include <ShapeProcess_ShapeContext.hxx>
#include <TopExp.hxx>
#include <TopExp_Explorer.hxx>
#include <TopTools_ShapeMapHasher.hxx>
#include <TopoDS.hxx>
#include <TopoDS_Shell.hxx>
#include <TopoDS_Solid.hxx>
#include <XSAlgo_ShapeProcessor.hxx>

#include <algorithm>
#include <atomic>
#include <cmath>
#include <exception>
#include <map>
#include <mutex>
#include <numeric>
#include <thread>

bool triangles_only(const TopoDS_Face& face) { return !BRep_Tool::IsGeometric(face); }

void repair(Body& body, Repair level) {
  TopExp_Explorer any(body.shape, TopAbs_FACE);
  if (any.More() && triangles_only(TopoDS::Face(any.Current()))) return; // nothing to repair, and it would lose them
  DE_ShapeFixParameters fix;
  fix.Tolerance3d = body.precision;
  fix.MaxTolerance3d = std::max(body.precision, 1.0);
  if (level == Repair::light) {
    const auto off = DE_ShapeFixParameters::FixMode::NotFix;
    fix.FixSelfIntersectionMode = off;
    fix.FixIntersectingEdgesMode = off;
    fix.FixNonAdjacentIntersectingEdgesMode = off;
    fix.FixSelfIntersectingEdgeMode = off;
    fix.FixIntersectingWiresMode = off;
  }
  ShapeProcess::OperationsFlags operations;
  operations.set(ShapeProcess::Operation::FixShape);
  XSAlgo_ShapeProcessor processor(fix);
  TopoDS_Shape repaired;
  attempt([&] { repaired = processor.ProcessShape(body.shape, operations, {}); });
  if (repaired.IsNull()) return; // keep what we had; its bad faces will be reported

  decltype(body.face_colors) colors;
  decltype(body.bad_faces) bad;
  const auto& changed = processor.GetContext()->Map();
  for (TopExp_Explorer face(body.shape, TopAbs_FACE); face.More(); face.Next()) {
    const TopoDS_Shape key = face.Current().Located(TopLoc_Location());
    const TopoDS_Shape* replacement = changed.Seek(key);
    if (!replacement) replacement = &key; // unchanged
    TopExp_Explorer now(*replacement, TopAbs_FACE);
    body.lost_faces += !now.More();
    const auto color = body.face_colors.find(key.TShape().get());
    for (; now.More(); now.Next()) {
      const TopoDS_TShape* face_now = now.Current().TShape().get();
      if (color != body.face_colors.end()) colors[face_now] = color->second;
      if (body.bad_faces.contains(key.TShape().get())) bad.insert(face_now);
    }
  }
  body.face_colors = std::move(colors);
  body.bad_faces = std::move(bad);
  // OCCT keeps only the shells of a solid that is not closed. Then a point in it would count as surely outside, as beside a sheet.
  if (body.shape.ShapeType() == TopAbs_SOLID && !TopExp_Explorer(repaired, TopAbs_SOLID).More()) {
    TopoDS_Shell shell;
    TopoDS_Solid solid;
    BRep_Builder().MakeShell(shell);
    for (TopExp_Explorer it(repaired, TopAbs_FACE); it.More(); it.Next()) BRep_Builder().Add(shell, it.Current());
    BRep_Builder().MakeSolid(solid);
    BRep_Builder().Add(solid, shell);
    repaired = solid;
  }
  body.shape = repaired;
}

namespace {

bool meshed(const TopoDS_Face& face, int* triangles = nullptr) {
  TopLoc_Location location;
  const auto mesh = BRep_Tool::Triangulation(face, location);
  if (triangles) *triangles = mesh.IsNull() ? 0 : mesh->NbTriangles();
  return !mesh.IsNull() && mesh->NbTriangles() > 0;
}

constexpr double smallest_step = 1e-6; // in mm; the mesher refuses anything below 1e-7

// Faces without triangles, each with an allowed error small enough to fit it.
std::vector<std::pair<double, TopoDS_Face>> unmeshed(const TopoDS_Shape& shape) {
  std::vector<std::pair<double, TopoDS_Face>> result;
  for (TopExp_Explorer it(shape, TopAbs_FACE); it.More(); it.Next()) {
    const TopoDS_Face face = TopoDS::Face(it.Current());
    if (meshed(face)) continue;
    Bnd_Box box;
    attempt([&] { BRepBndLib::Add(face, box, false); });
    const double size = box.IsVoid() ? 0 : 0.1 * std::sqrt(box.SquareExtent());
    if (size > smallest_step && std::isfinite(size)) result.push_back({size, face});
  }
  return result;
}

} // namespace

void quick_mesh(const Body& body, double deflection, bool parallel) {
  // Faces without triangles are reported.
  attempt([&] { BRepMesh_IncrementalMesh(body.shape, std::max(deflection, smallest_step), false, 0.5, parallel); });
}

MeshCount mesh(const Body& body, double deflection, bool parallel) {
  quick_mesh(body, deflection, parallel);
  // A face not much bigger than the allowed error collapses to nothing, so mesh again, sized to fit it. Do the
  // whole body if that is cheap, because then neighbours still meet exactly. Otherwise only the face.
  if (auto missing = unmeshed(body.shape); !missing.empty()) {
    double finest = deflection;
    for (const auto& [size, face] : missing) finest = std::min(finest, size);
    if (finest < deflection && finest >= deflection / 10) {
      quick_mesh(body, finest, parallel);
      missing = unmeshed(body.shape);
    }
    // Whether a boundary crosses itself, which defeats the mesher, depends on the exact step. So try others,
    // coarser ones too: a slightly rough face is better than a hole.
    for (const auto& [size, face] : missing)
      for (const double step : {size, deflection / 4, deflection * 4, deflection / 16, deflection * 10}) {
        BRepTools::Clean(face);
        attempt([&] { BRepMesh_IncrementalMesh(face, std::max(std::min(step, size), smallest_step), false, 0.5, false); });
        if (meshed(face)) break;
      }
  }
  MeshCount count{body.lost_faces, body.lost_faces, 0};
  for (TopExp_Explorer it(body.shape, TopAbs_FACE); it.More(); it.Next()) {
    int triangles = 0;
    count.faces++;
    const bool good = meshed(TopoDS::Face(it.Current()), &triangles) && !body.bad_faces.contains(it.Current().TShape().get());
    count.failed_faces += !good;
    count.triangles += triangles;
  }
  return count;
}

namespace {

void add_exact(const std::vector<std::pair<const Body*, TopLoc_Location>>& placed, Bnd_Box& result) {
  // An exact box takes up to a second per freeform face, so only work out the faces that could touch a side:
  // for each side, go through the faces by how far out their mesh reaches, and stop when no other can beat it.
  struct Candidate {
    double reach[6]; // -x -y -z +x +y +z, never less than the true value
    TopoDS_Shape face;
    bool done = false;
  };
  std::vector<Candidate> candidates;
  for (const auto& [body, location] : placed)
    for (TopExp_Explorer it(body->shape, TopAbs_FACE); it.More(); it.Next()) {
      TopLoc_Location local;
      const auto triangles = BRep_Tool::Triangulation(TopoDS::Face(it.Current()), local);
      if (triangles_only(TopoDS::Face(it.Current()))) {
        for (int i = 1; !triangles.IsNull() && i <= triangles->NbNodes(); i++)
          result.Add(triangles->Node(i).Transformed((location * local).Transformation()));
        continue;
      }
      Bnd_Box box;
      attempt([&] { BRepBndLib::Add(it.Current(), box, true); });
      if (box.IsVoid() || box.IsOpen()) continue; // a damaged face can get a surface without an end
      if (!triangles.IsNull()) box.Enlarge(triangles->Deflection());
      Candidate next{{}, it.Current().Moved(location)};
      const Bnd_Box moved = box.Transformed(location.Transformation());
      const gp_Pnt low = moved.CornerMin(), high = moved.CornerMax();
      for (int axis = 0; axis < 3; axis++) next.reach[axis] = -low.Coord(axis + 1), next.reach[axis + 3] = high.Coord(axis + 1);
      candidates.push_back(std::move(next));
    }
  for (int side = 0; side < 6; side++) {
    std::sort(candidates.begin(), candidates.end(), [&](const auto& a, const auto& b) { return a.reach[side] > b.reach[side]; });
    for (Candidate& next : candidates) {
      if (!result.IsVoid()) {
        const double now = side < 3 ? -result.CornerMin().Coord(side + 1) : result.CornerMax().Coord(side - 2);
        if (next.reach[side] <= now) break;
      }
      if (!next.done && !attempt([&] { BRepBndLib::AddOptimal(next.face, result, false, false); }))
        BRepBndLib::Add(next.face, result, true);
      next.done = true;
    }
  }
}

// Moves and quarter turns: the box of the turned body is the turned box.
bool keeps_axes(const gp_Trsf& t) {
  for (int row = 1; row <= 3; row++)
    for (int column = 1; column <= 3; column++)
      if (const double v = std::abs(t.Value(row, column)); v > 1e-12 && std::abs(v - 1) > 1e-12) return false;
  return true;
}

} // namespace

Bnd_Box exact_box(const Body& body) {
  Bnd_Box result;
  add_exact({{&body, TopLoc_Location()}}, result);
  return result;
}

Bnd_Box exact_box(const Model& model) {
  Bnd_Box result;
  std::vector<std::pair<const Body*, TopLoc_Location>> turned;
  for (const Node& node : model.nodes) {
    if (node.body < 0) continue;
    const Body& body = model.bodies[node.body];
    const gp_Trsf place = node.world.Transformation();
    if (!keeps_axes(place)) turned.push_back({&body, node.world});
    else if (!body.box.IsVoid()) result.Add(body.box.Transformed(place));
  }
  add_exact(turned, result);
  return result;
}

std::vector<std::vector<int>> independent_groups(const std::vector<Body>& bodies) {
  std::vector<int> parent(bodies.size()), faces(bodies.size());
  std::iota(parent.begin(), parent.end(), 0);
  const auto find = [&](int i) {
    while (parent[i] != i) i = parent[i] = parent[parent[i]];
    return i;
  };
  std::unordered_map<const TopoDS_TShape*, int> owner;
  for (int i = 0; i < int(bodies.size()); i++) {
    NCollection_IndexedMap<TopoDS_Shape, TopTools_ShapeMapHasher> parts;
    TopExp::MapShapes(bodies[i].shape, parts, false, false);
    for (const TopoDS_Shape& part : parts) {
      faces[i] += part.ShapeType() == TopAbs_FACE;
      auto [entry, added] = owner.try_emplace(part.TShape().get(), i);
      if (!added) parent[find(i)] = find(entry->second);
    }
  }
  std::map<int, std::vector<int>> groups;
  for (int i = 0; i < int(bodies.size()); i++) groups[find(i)].push_back(i);
  std::vector<std::vector<int>> result;
  for (auto& [root, members] : groups) result.push_back(std::move(members));
  const auto size = [&](const std::vector<int>& g) {
    return std::accumulate(g.begin(), g.end(), 0, [&](int sum, int i) { return sum + faces[i]; });
  };
  std::stable_sort(result.begin(), result.end(), [&](const auto& a, const auto& b) { return size(a) > size(b); });
  return result;
}

void parallel_for(int count, int threads, const std::function<void(int)>& work) {
  std::atomic<int> next = 0;
  std::exception_ptr failure;
  std::mutex lock;
  auto run = [&] {
    for (int i; (i = next++) < count;) {
      try {
        work(i);
      } catch (...) {
        std::lock_guard guard(lock);
        if (!failure) failure = std::current_exception();
      }
    }
  };
  {
    std::vector<std::jthread> pool;
    for (int i = 1; i < std::min(threads, count); i++) pool.emplace_back(run);
    run();
  }
  if (failure) std::rethrow_exception(failure);
}
