#pragma once
#include "reader.h"

#include <functional>

enum class Repair { off, light, full };

// Adds the 2D edge curves that meshing needs, and fixes what else is wrong. Face colors follow.
void repair(Body& body, Repair level);

struct MeshCount {
  int faces = 0, failed_faces = 0, triangles = 0;
};

// `deflection` is the largest allowed distance, in mm, between the mesh and the true surface.
MeshCount mesh(const Body& body, double deflection, bool parallel);

// Runs work(i) for i in [0, count) on `threads` threads, taking items in the given order.
void parallel_for(int count, int threads, const std::function<void(int)>& work);
