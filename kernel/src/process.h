#pragma once
#include "reader.h"

#include <Bnd_Box.hxx>
#include <Standard_OutOfMemory.hxx>
#include <TopoDS_Face.hxx>

#include <functional>
#include <new>
#include <vector>

// OCCT throws on some broken geometry. One bad face or edge must not lose the whole file, but running out of memory
// must, or a model with holes would look finished.
template <class Work> bool attempt(const Work& work) {
  try {
    work();
    return true;
  } catch (const std::bad_alloc&) {
    throw;
  } catch (const Standard_OutOfMemory&) {
    throw;
  } catch (const std::exception&) {
    return false;
  }
}

enum class Repair { light, full };

// Adds the 2D edge curves that meshing needs, and fixes what else is wrong. Face colors follow. Counts lost faces.
void repair(Body& body, Repair level);

struct MeshCount { // lost faces are failed faces
  int faces = 0, failed_faces = 0, triangles = 0;
};

// `deflection` is the largest allowed distance, in mm, between the mesh and the true surface.
void quick_mesh(const Body& body, double deflection, bool parallel); // leaves out the faces that fail
MeshCount mesh(const Body& body, double deflection, bool parallel);

// Some files hold ready-made triangles for a face, and no surface.
bool triangles_only(const TopoDS_Face& face);

// The box around a meshed body, from the exact surfaces and not the triangles.
Bnd_Box exact_box(const Body& body);
// The same for the whole model. Needs Body::box.
Bnd_Box exact_box(const Model& model);

// Bodies grouped so that no two groups share a face, edge or vertex, largest group first.
// Repair writes to shared edges, so a group must stay on one thread.
std::vector<std::vector<int>> independent_groups(const std::vector<Body>& bodies);

// Runs work(i) for i in [0, count) on `threads` threads, taking items in the given order.
void parallel_for(int count, int threads, const std::function<void(int)>& work);
