#pragma once
#include <Bnd_Box.hxx>
#include <TopLoc_Location.hxx>
#include <TopoDS_Shape.hxx>
#include <TopoDS_TShape.hxx>

#include <array>
#include <filesystem>
#include <optional>
#include <string>
#include <unordered_map>
#include <unordered_set>
#include <vector>

using Color = std::array<float, 4>; // sRGB + opacity

// One unique body. Repeats are Nodes that point at the same body.
struct Body {
  TopoDS_Shape shape; // identity location, millimetres
  std::string name;
  std::optional<Color> color;
  std::unordered_map<const TopoDS_TShape*, Color> face_colors;
  double precision = 1e-4; // the file's stated uncertainty, used as the repair tolerance
  std::string part_id, description, material;
  std::vector<std::string> layers;
  std::vector<std::pair<std::string, std::string>> properties;
  std::unordered_set<const TopoDS_TShape*> bad_faces; // read without one of their boundaries
  int lost_faces = 0; // in the file, but impossible to read, or thrown away by the repair
  Bnd_Box box; // exact, once finely meshed
};

// Something the file says in words, such as who approved a part.
struct Stated {
  std::string of; // the part or assembly, if it has no bodies. Empty for the whole file
  std::string name, value;
  std::vector<int> bodies; // of the part, in Model::bodies
};

struct FileInfo {
  std::string name, schema, description, author, organization, system, preprocessor, date, unit;
  std::vector<Stated> stated;
};

struct Node {
  std::string name;
  int parent = -1;
  int body = -1; // index into Model::bodies, -1 for assemblies
  TopLoc_Location world;
  std::optional<Color> color; // overrides the body's own color
  bool hidden = false;
};

struct Model {
  FileInfo file;
  std::vector<Body> bodies;
  std::vector<Node> nodes; // parents come before children
  int missing_parts = 0;   // parts named in the file with no geometry in it, e.g. external references
  int unplaced_parts = 0;  // the file does not say where they go
  int lost_faces = 0;      // impossible to read, in a body that is not there either
  double parse_ms = 0, build_ms = 0;
};

// Throws std::exception with a readable message. Never opens any file but `path`.
Model read_step(const std::filesystem::path& path);
