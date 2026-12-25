#pragma once
#include "process.h"
#include "reader.h"

#include <NCollection_IndexedMap.hxx>
#include <TopoDS_Face.hxx>
#include <TopTools_ShapeMapHasher.hxx>
#include <gp_Pln.hxx>

#include <string>
#include <vector>

// What the kernel writes to stdout: `u32 kind, u32 bytes`, then that many bytes. Little-endian.
// crates/core/src/load.rs reads it, and trusts none of it.
enum class Record : uint32_t { structure = 1, body = 2, done = 3 };
enum class Stage : uint32_t { preview = 0, coarse = 1, fine = 2 };

// Thread-safe. Ends the process if the reader has gone away.
void send(Record kind, const std::vector<char>& payload);

// Names, tree, placements, colors and metadata, as JSON.
std::vector<char> structure_json(const Model& model);

using ShapeMap = NCollection_IndexedMap<TopoDS_Shape, TopTools_ShapeMapHasher>;

// The numbers behind IDs such as f17 and e5. Seams and edges without a length get none, because nobody sees them.
struct Numbered {
  ShapeMap faces, edges;
};
Numbered number(const TopoDS_Shape& body);

// Mesh, edge lines and, at the fine stage, the exact face and edge tables.
std::vector<char> pack(int index, const Body& body, Stage stage);

// The same for a cut: its lines, and the faces between them, which all lie in one plane.
std::vector<char> pack(int index, const ShapeMap& lines, const std::vector<TopoDS_Face>& faces, const gp_Pln& plane, double allowed_error, Stage stage);
