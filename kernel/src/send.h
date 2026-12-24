#pragma once
#include "process.h"
#include "reader.h"

#include <string>
#include <vector>

// What the kernel writes to stdout: `u32 kind, u32 bytes`, then that many bytes. Little-endian.
// crates/core/src/kernel.rs reads it, and trusts none of it.
enum class Record : uint32_t { structure = 1, body = 2, done = 3 };
enum class Stage : uint32_t { preview = 0, coarse = 1, fine = 2 };

// Thread-safe. Ends the process if the reader has gone away.
void send(Record kind, const std::vector<char>& payload);

// Names, tree, placements, colors and metadata, as JSON.
std::vector<char> structure_json(const Model& model);

// Mesh, edge lines and, at the fine stage, the exact face and edge tables.
struct Packed {
  std::vector<char> bytes;
  int failed_faces = 0;
};
Packed pack(int index, const Body& body, Stage stage);

std::string quoted(const std::string& s);
