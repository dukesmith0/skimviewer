#include "process.h"

#include <BRepMesh_IncrementalMesh.hxx>
#include <BRep_Tool.hxx>
#include <Poly_Triangulation.hxx>
#include <ShapeProcess_ShapeContext.hxx>
#include <TopExp_Explorer.hxx>
#include <TopoDS.hxx>
#include <XSAlgo_ShapeProcessor.hxx>

#include <algorithm>
#include <atomic>
#include <exception>
#include <mutex>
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

MeshCount mesh(const Body& body, double deflection, bool parallel) {
  BRepMesh_IncrementalMesh(body.shape, deflection, false, 0.5, parallel);
  MeshCount count;
  for (TopExp_Explorer face(body.shape, TopAbs_FACE); face.More(); face.Next()) {
    TopLoc_Location location;
    const auto triangles = BRep_Tool::Triangulation(TopoDS::Face(face.Current()), location);
    count.faces++;
    if (triangles.IsNull() || triangles->NbTriangles() == 0)
      count.failed_faces++;
    else
      count.triangles += triangles->NbTriangles();
  }
  return count;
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
