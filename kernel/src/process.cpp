#include "process.h"

#include <BRepBndLib.hxx>
#include <BRepMesh_IncrementalMesh.hxx>
#include <BRepTools.hxx>
#include <BRep_Tool.hxx>
#include <Bnd_Box.hxx>
#include <NCollection_IndexedMap.hxx>
#include <Poly_Triangulation.hxx>
#include <ShapeProcess_ShapeContext.hxx>
#include <TopExp.hxx>
#include <TopExp_Explorer.hxx>
#include <TopTools_ShapeMapHasher.hxx>
#include <TopoDS.hxx>
#include <XSAlgo_ShapeProcessor.hxx>

#include <algorithm>
#include <atomic>
#include <cmath>
#include <exception>
#include <map>
#include <mutex>
#include <numeric>
#include <thread>

void repair(Body& body, Repair level) {
  if (level == Repair::off) return;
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
  const TopoDS_Shape repaired = processor.ProcessShape(body.shape, operations, {});
  if (repaired.IsNull()) return; // keep what we had; its bad faces will be reported

  std::unordered_map<const TopoDS_TShape*, Color> colors;
  if (!body.face_colors.empty()) {
    const auto& changed = processor.GetContext()->Map();
    for (TopExp_Explorer face(body.shape, TopAbs_FACE); face.More(); face.Next()) {
      const auto color = body.face_colors.find(face.Current().TShape().get());
      if (color == body.face_colors.end()) continue;
      const TopoDS_Shape key = face.Current().Located(TopLoc_Location());
      const TopoDS_Shape* replacement = changed.Seek(key);
      if (!replacement) replacement = &key;
      for (TopExp_Explorer now(*replacement, TopAbs_FACE); now.More(); now.Next())
        colors[now.Current().TShape().get()] = color->second;
    }
  }
  body.face_colors = std::move(colors);
  body.shape = repaired;
}

namespace {

bool meshed(const TopoDS_Face& face, int* triangles = nullptr) {
  TopLoc_Location location;
  const auto mesh = BRep_Tool::Triangulation(face, location);
  if (triangles) *triangles = mesh.IsNull() ? 0 : mesh->NbTriangles();
  return !mesh.IsNull() && mesh->NbTriangles() > 0;
}

// Faces without triangles, each with an allowed error small enough to fit it.
std::vector<std::pair<double, TopoDS_Face>> unmeshed(const TopoDS_Shape& shape) {
  std::vector<std::pair<double, TopoDS_Face>> result;
  for (TopExp_Explorer it(shape, TopAbs_FACE); it.More(); it.Next()) {
    const TopoDS_Face face = TopoDS::Face(it.Current());
    if (meshed(face)) continue;
    Bnd_Box box;
    BRepBndLib::Add(face, box, false);
    if (!box.IsVoid() && box.SquareExtent() > 0) result.push_back({0.1 * std::sqrt(box.SquareExtent()), face});
  }
  return result;
}

} // namespace

MeshCount mesh(const Body& body, double deflection, bool parallel) {
  BRepMesh_IncrementalMesh(body.shape, deflection, false, 0.5, parallel);
  // A face not much bigger than the allowed error collapses to nothing, so mesh again, sized to fit it. Do the
  // whole body if that is cheap, because then neighbours still meet exactly. Otherwise only the face.
  if (auto missing = unmeshed(body.shape); !missing.empty()) {
    double finest = deflection;
    for (const auto& [size, face] : missing) finest = std::min(finest, size);
    if (finest < deflection && finest >= deflection / 10) {
      BRepMesh_IncrementalMesh(body.shape, finest, false, 0.5, parallel);
      missing = unmeshed(body.shape);
    }
    // Whether a boundary crosses itself, which defeats the mesher, depends on the exact step. So try others,
    // coarser ones too: a slightly rough face is better than a hole.
    for (const auto& [size, face] : missing)
      for (const double step : {size, deflection / 4, deflection * 4, deflection / 16, deflection * 10}) {
        BRepTools::Clean(face);
        BRepMesh_IncrementalMesh(face, std::min(step, size), false, 0.5, false);
        if (meshed(face)) break;
      }
  }
  MeshCount count;
  for (TopExp_Explorer it(body.shape, TopAbs_FACE); it.More(); it.Next()) {
    int triangles = 0;
    count.faces++;
    count.failed_faces += !meshed(TopoDS::Face(it.Current()), &triangles);
    count.triangles += triangles;
  }
  return count;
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
