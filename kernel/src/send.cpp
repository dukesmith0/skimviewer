#include "send.h"

#include <BRepAdaptor_Curve.hxx>
#include <BRepAdaptor_Surface.hxx>
#include <BRepGProp.hxx>
#include <BRepLib_ToolTriangulatedShape.hxx>
#include <BRep_Tool.hxx>
#include <GCPnts_AbscissaPoint.hxx>
#include <GProp_GProps.hxx>
#include <NCollection_IndexedMap.hxx>
#include <Poly_Connect.hxx>
#include <Poly_PolygonOnTriangulation.hxx>
#include <Poly_Triangulation.hxx>
#include <TopExp.hxx>
#include <TopExp_Explorer.hxx>
#include <TopTools_ShapeMapHasher.hxx>
#include <TopoDS.hxx>
#include <gp_Vec.hxx>

#include <algorithm>
#include <cmath>
#include <cstdio>
#include <cstdlib>
#include <mutex>

namespace {

// These three match the `#[repr(C)]` structs in crates/core/src/model.rs field for field.
struct BodyHeader {
  uint32_t body, stage, vertices, indices, faces, edges, edge_points, face_edges;
  double origin[3], low[3], high[3]; // low and high: exact box, at the fine stage
};
struct FaceRecord {
  uint32_t kind, first_index, index_count, first_edge, edge_count, color, flags, pad;
  double area, radius, radius2, origin[3], axis[3], x_axis[3];
};
struct EdgeRecord {
  uint32_t kind, first_point, point_count, pad;
  double length, radius, center[3], axis[3], start[3], end[3];
};
static_assert(sizeof(BodyHeader) == 104 && sizeof(FaceRecord) == 128 && sizeof(EdgeRecord) == 128);

enum FaceFlag : uint32_t { failed = 1, reversed = 2, approximate = 4 };

template <class T> void append(std::vector<char>& out, const std::vector<T>& values) {
  const char* data = reinterpret_cast<const char*>(values.data());
  out.insert(out.end(), data, data + values.size() * sizeof(T));
}

template <class P> void set(double (&to)[3], const P& p) { to[0] = p.X(), to[1] = p.Y(), to[2] = p.Z(); }

uint32_t rgba8(const Color& c) {
  const auto byte = [](float v) { return uint32_t(std::lround(std::clamp(v, 0.f, 1.f) * 255)); };
  return byte(c[0]) | byte(c[1]) << 8 | byte(c[2]) << 16 | std::max(byte(c[3]), 1u) << 24; // 0 means "no color"
}

uint32_t surface_kind(GeomAbs_SurfaceType type) {
  switch (type) {
    case GeomAbs_Plane: return 1;
    case GeomAbs_Cylinder: return 2;
    case GeomAbs_Cone: return 3;
    case GeomAbs_Sphere: return 4;
    case GeomAbs_Torus: return 5;
    default: return 0;
  }
}

// OCCT throws on some broken geometry. One bad face or edge must not lose the whole file.
template <class Work> bool attempt(const Work& work) {
  try {
    work();
    return true;
  } catch (const std::exception&) {
    return false;
  }
}

void describe(const TopoDS_Face& face, FaceRecord& record) {
  const BRepAdaptor_Surface surface(face);
  record.kind = surface_kind(surface.GetType());
  const auto frame = [&](const gp_Ax3& ax) {
    set(record.origin, ax.Location());
    set(record.axis, ax.Direction());
    set(record.x_axis, ax.XDirection());
  };
  switch (surface.GetType()) {
    case GeomAbs_Plane: {
      gp_Dir normal = surface.Plane().Axis().Direction();
      if (!surface.Plane().Direct()) normal.Reverse(); // so that the normal is always du x dv
      frame(surface.Plane().Position());
      set(record.axis, normal);
      break;
    }
    case GeomAbs_Cylinder:
      frame(surface.Cylinder().Position());
      record.radius = surface.Cylinder().Radius();
      break;
    case GeomAbs_Cone:
      frame(surface.Cone().Position());
      record.radius = surface.Cone().RefRadius();
      record.radius2 = surface.Cone().SemiAngle();
      break;
    case GeomAbs_Sphere:
      frame(surface.Sphere().Position());
      record.radius = surface.Sphere().Radius();
      break;
    case GeomAbs_Torus:
      frame(surface.Torus().Position());
      record.radius = surface.Torus().MajorRadius();
      record.radius2 = surface.Torus().MinorRadius();
      break;
    default: break;
  }
  GProp_GProps properties;
  BRepGProp::SurfaceProperties(face, properties);
  record.area = std::abs(properties.Mass());
}

void describe(const TopoDS_Edge& edge, EdgeRecord& record) {
  const BRepAdaptor_Curve curve(edge);
  record.length = GCPnts_AbscissaPoint::Length(curve);
  set(record.start, curve.Value(curve.FirstParameter()));
  set(record.end, curve.Value(curve.LastParameter()));
  if (curve.GetType() == GeomAbs_Line) {
    record.kind = 1;
    set(record.center, curve.Line().Location());
    set(record.axis, curve.Line().Direction());
  } else if (curve.GetType() == GeomAbs_Circle) {
    record.kind = 2;
    record.radius = curve.Circle().Radius();
    set(record.center, curve.Circle().Location());
    set(record.axis, curve.Circle().Axis().Direction());
  }
}

std::mutex output;

} // namespace

void send(Record kind, const std::vector<char>& payload) {
  if (payload.size() > UINT32_MAX) throw std::runtime_error("one body is too large to send");
  const uint32_t head[2] = {uint32_t(kind), uint32_t(payload.size())};
  std::lock_guard guard(output);
  if (std::fwrite(head, sizeof head, 1, stdout) != 1 ||
      (!payload.empty() && std::fwrite(payload.data(), payload.size(), 1, stdout) != 1) || std::fflush(stdout))
    std::_Exit(3);
}

std::vector<char> pack(int index, const Body& body, Stage stage) {
  std::vector<gp_Pnt> points;
  std::vector<float> normals, positions, line;
  std::vector<uint32_t> indices, face_edges;
  std::vector<FaceRecord> faces;
  std::vector<EdgeRecord> edges;
  std::vector<gp_Pnt> edge_points;
  std::vector<char> result;

  NCollection_IndexedMap<TopoDS_Shape, TopTools_ShapeMapHasher> face_map, edge_map;
  TopExp::MapShapes(body.shape, TopAbs_FACE, face_map);
  for (const TopoDS_Shape& shape : face_map) {
    const TopoDS_Face face = TopoDS::Face(shape);
    FaceRecord record{};
    record.first_index = uint32_t(indices.size());
    record.first_edge = uint32_t(face_edges.size());
    if (const auto color = body.face_colors.find(face.TShape().get()); color != body.face_colors.end())
      record.color = rgba8(color->second);
    const bool flipped = face.Orientation() == TopAbs_REVERSED;
    if (flipped) record.flags |= reversed;

    TopLoc_Location location;
    const auto mesh = BRep_Tool::Triangulation(face, location);
    const auto shade = [&] {
      Poly_Connect connect(mesh);
      BRepLib_ToolTriangulatedShape::ComputeNormals(face, mesh, connect);
    };
    if (mesh.IsNull() || mesh->NbTriangles() == 0 || !attempt(shade)) {
      record.flags |= failed;
    } else {
      const gp_Trsf place = location.Transformation();
      const uint32_t first = uint32_t(points.size());
      for (int i = 1; i <= mesh->NbNodes(); i++) {
        points.push_back(mesh->Node(i).Transformed(place));
        gp_Dir normal = mesh->Normal(i).Transformed(place);
        if (flipped) normal.Reverse();
        normals.insert(normals.end(), {float(normal.X()), float(normal.Y()), float(normal.Z())});
      }
      for (int i = 1; i <= mesh->NbTriangles(); i++) {
        int a, b, c;
        mesh->Triangle(i).Get(a, b, c);
        if (flipped != place.IsNegative()) std::swap(b, c);
        indices.insert(indices.end(), {first + a - 1, first + b - 1, first + c - 1});
      }
    }
    record.index_count = uint32_t(indices.size()) - record.first_index;

    for (TopExp_Explorer it(face, TopAbs_EDGE); it.More(); it.Next()) {
      const TopoDS_Edge edge = TopoDS::Edge(it.Current());
      if (BRep_Tool::Degenerated(edge) || BRep_Tool::IsClosed(edge, face)) continue; // not a visible boundary
      const int known = edge_map.Extent();
      const int id = edge_map.Add(edge);
      face_edges.push_back(uint32_t(id - 1));
      if (id <= known) continue;
      EdgeRecord line_record{};
      line_record.first_point = uint32_t(edge_points.size());
      occ::handle<Poly_PolygonOnTriangulation> polygon;
      occ::handle<Poly_Triangulation> beside; // of any face at this edge, as this one may have failed
      TopLoc_Location place;
      BRep_Tool::PolygonOnTriangulation(edge, polygon, beside, place);
      double length = 0;
      for (int i = 1; !polygon.IsNull() && i <= polygon->NbNodes(); i++) {
        edge_points.push_back(beside->Node(polygon->Node(i)).Transformed(place.Transformation()));
        if (i > 1) length += edge_points.back().Distance(*(edge_points.end() - 2));
      }
      line_record.point_count = uint32_t(edge_points.size()) - line_record.first_point;
      if (stage == Stage::fine && !attempt([&] { describe(edge, line_record); })) {
        line_record = {0, line_record.first_point, line_record.point_count, 0, length};
      }
      edges.push_back(line_record);
    }
    record.edge_count = uint32_t(face_edges.size()) - record.first_edge;
    if (triangles_only(face)) {
      record.flags |= approximate;
      for (size_t i = record.first_index; i < indices.size(); i += 3)
        record.area += gp_Vec(points[indices[i]], points[indices[i + 1]]).Crossed(gp_Vec(points[indices[i]], points[indices[i + 2]])).Magnitude() / 2;
    } else if (stage == Stage::fine && !attempt([&] { describe(face, record); })) {
      record.kind = 0;
      record.flags |= approximate;
    }
    faces.push_back(record);
  }
  FaceRecord lost{};
  lost.flags = failed, lost.first_index = uint32_t(indices.size()), lost.first_edge = uint32_t(face_edges.size());
  faces.insert(faces.end(), body.lost_faces, lost);

  // Vertices are stored in 32 bits, so measure them from the middle of the body, not from a far-away origin.
  gp_XYZ low(0, 0, 0), high(0, 0, 0);
  for (size_t i = 0; i < points.size(); i++)
    for (int axis = 1; axis <= 3; axis++) {
      const double v = points[i].Coord(axis);
      low.SetCoord(axis, i ? std::min(low.Coord(axis), v) : v);
      high.SetCoord(axis, i ? std::max(high.Coord(axis), v) : v);
    }
  const gp_XYZ origin = (low + high) * 0.5;
  const auto shrink = [&](const std::vector<gp_Pnt>& from) {
    std::vector<float> to;
    to.reserve(from.size() * 3);
    for (const gp_Pnt& p : from)
      to.insert(to.end(), {float(p.X() - origin.X()), float(p.Y() - origin.Y()), float(p.Z() - origin.Z())});
    return to;
  };

  BodyHeader header{uint32_t(index), uint32_t(stage), uint32_t(points.size()), uint32_t(indices.size()), uint32_t(faces.size()),
                    uint32_t(edges.size()), uint32_t(edge_points.size()), uint32_t(face_edges.size()), {}, {}, {}};
  set(header.origin, gp_Pnt(origin));
  if (stage == Stage::fine && !body.box.IsVoid()) set(header.low, body.box.CornerMin()), set(header.high, body.box.CornerMax());
  append(result, std::vector{header});
  append(result, faces);
  append(result, edges);
  append(result, shrink(points));
  append(result, normals);
  append(result, shrink(edge_points));
  append(result, indices);
  append(result, face_edges);
  return result;
}

static std::string quoted(const std::string& s) {
  std::string out = "\"";
  for (const char c : s) {
    if (c == '"' || c == '\\') out += '\\', out += c;
    else if (static_cast<unsigned char>(c) < 0x20) {
      char escape[8];
      std::snprintf(escape, sizeof escape, "\\u%04x", c);
      out += escape;
    } else out += c;
  }
  return out + "\"";
}

std::vector<char> structure_json(const Model& model) {
  std::string out = "{\"file\":{";
  const FileInfo& f = model.file;
  const std::pair<const char*, const std::string&> fields[] = {
    {"name", f.name}, {"schema", f.schema}, {"description", f.description}, {"author", f.author},
    {"organization", f.organization}, {"system", f.system}, {"preprocessor", f.preprocessor}, {"date", f.date}, {"unit", f.unit}};
  const char* comma = "";
  for (const auto& [key, value] : fields) out += comma + quoted(key) + ":" + quoted(value), comma = ",";
  out += "},\"missing_parts\":" + std::to_string(model.missing_parts) + ",\"unplaced_parts\":" + std::to_string(model.unplaced_parts) +
         ",\"lost_faces\":" + std::to_string(model.lost_faces);

  const auto color = [](const std::optional<Color>& c) { return c ? std::to_string(rgba8(*c)) : std::string("0"); };
  out += ",\"bodies\":[";
  comma = "";
  for (const Body& body : model.bodies) {
    out += std::string(comma) + "{\"name\":" + quoted(body.name) + ",\"color\":" + color(body.color) + ",\"part_id\":" + quoted(body.part_id) +
           ",\"description\":" + quoted(body.description) + ",\"material\":" + quoted(body.material) + ",\"layers\":[";
    const char* inner = "";
    for (const std::string& layer : body.layers) out += inner + quoted(layer), inner = ",";
    out += "],\"properties\":[";
    inner = "";
    for (const auto& [key, value] : body.properties) out += std::string(inner) + "[" + quoted(key) + "," + quoted(value) + "]", inner = ",";
    out += "]}";
    comma = ",";
  }
  out += "],\"nodes\":[";
  comma = "";
  for (const Node& node : model.nodes) {
    out += std::string(comma) + "{\"name\":" + quoted(node.name) + ",\"parent\":" + std::to_string(node.parent) +
           ",\"body\":" + std::to_string(node.body) + ",\"color\":" + color(node.color) + ",\"hidden\":" + (node.hidden ? "true" : "false");
    if (!node.world.IsIdentity()) {
      out += ",\"transform\":[";
      const gp_Trsf t = node.world.Transformation();
      for (int row = 1; row <= 3; row++)
        for (int column = 1; column <= 4; column++) {
          char number[40];
          std::snprintf(number, sizeof number, "%s%.17g", row + column > 2 ? "," : "", t.Value(row, column));
          out += number;
        }
      out += "]";
    }
    out += "}";
    comma = ",";
  }
  out += "]}";
  return {out.begin(), out.end()};
}
