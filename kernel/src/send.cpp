#include "send.h"

#include <BRepAdaptor_Curve.hxx>
#include <BRepAdaptor_Surface.hxx>
#include <BRepGProp.hxx>
#include <BRepLib_ToolTriangulatedShape.hxx>
#include <BRepMesh_IncrementalMesh.hxx>
#include <BRep_Tool.hxx>
#include <GCPnts_AbscissaPoint.hxx>
#include <GCPnts_TangentialDeflection.hxx>
#include <GProp_GProps.hxx>
#include <Geom2dAdaptor_Curve.hxx>
#include <MathInteg_Kronrod.hxx>
#include <Poly_Connect.hxx>
#include <Poly_PolygonOnTriangulation.hxx>
#include <Poly_Triangulation.hxx>
#include <Precision.hxx>
#include <TopExp.hxx>
#include <TopExp_Explorer.hxx>
#include <ShapeAnalysis_CanonicalRecognition.hxx>
#include <TopoDS.hxx>
#include <gp_Circ.hxx>
#include <gp_Cone.hxx>
#include <gp_Cylinder.hxx>
#include <gp_Lin.hxx>
#include <gp_Pln.hxx>
#include <gp_Sphere.hxx>
#include <gp_Torus.hxx>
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
  uint32_t kind, first_point, point_count, flags;
  double length, radius, center[3], axis[3], start[3], end[3];
};
static_assert(sizeof(BodyHeader) == 104 && sizeof(FaceRecord) == 128 && sizeof(EdgeRecord) == 128);

// Those with bad geometry are not what the file says, or not there at all. The others that failed only have no triangles.
enum Flag : uint32_t { failed = 1, reversed = 2, approximate = 4, recognized = 8, bad_geometry = 16, rough_area = 32 };

template <class T> void append(std::vector<char>& out, const std::vector<T>& values) {
  const char* data = reinterpret_cast<const char*>(values.data());
  out.insert(out.end(), data, data + values.size() * sizeof(T));
}

template <class P> void set(double (&to)[3], const P& p) { to[0] = p.X(), to[1] = p.Y(), to[2] = p.Z(); }

uint32_t rgba8(const Color& c) {
  const auto byte = [](float v) { return uint32_t(std::lround(std::clamp(v, 0.f, 1.f) * 255)); };
  return byte(c[0]) | byte(c[1]) << 8 | byte(c[2]) << 16 | std::max(byte(c[3]), 1u) << 24; // 0 means "no color"
}

void place(FaceRecord& record, uint32_t kind, const gp_Ax3& at, double radius = 0, double radius2 = 0) {
  record.kind = kind, record.radius = radius, record.radius2 = radius2;
  set(record.origin, at.Location());
  set(record.axis, at.Direction());
  set(record.x_axis, at.XDirection());
}

// The kinds are those of FACE_KINDS in crates/core/src/model.rs.
void fill(FaceRecord& record, const gp_Pln& plane) {
  gp_Ax3 at = plane.Position();
  if (!at.Direct()) at.ZReverse(); // so that the normal is always du x dv
  place(record, 1, at);
}
void fill(FaceRecord& record, const gp_Cylinder& s) { place(record, 2, s.Position(), s.Radius()); }
void fill(FaceRecord& record, const gp_Cone& s) { place(record, 3, s.Position(), s.RefRadius(), s.SemiAngle()); }
void fill(FaceRecord& record, const gp_Sphere& s) { place(record, 4, s.Position(), s.Radius()); }
void fill(FaceRecord& record, const gp_Torus& s) { place(record, 5, s.Position(), s.MajorRadius(), s.MinorRadius()); }

void fill(EdgeRecord& record, const gp_Lin& line) {
  record.kind = 1;
  set(record.center, line.Location());
  set(record.axis, line.Direction());
}
void fill(EdgeRecord& record, const gp_Circ& circle) {
  record.kind = 2, record.radius = circle.Radius();
  set(record.center, circle.Location());
  set(record.axis, circle.Axis().Direction());
}

// Some programs write everything as splines. This finds out what they really are, to a ten-thousandth of a millimeter.
constexpr double recognition = 1e-4;

void recognize(const TopoDS_Face& face, FaceRecord& record) {
  ShapeAnalysis_CanonicalRecognition really(face);
  gp_Pln plane;
  gp_Cylinder cylinder;
  gp_Cone cone;
  gp_Sphere sphere;
  if (really.IsPlane(recognition, plane)) {
    // It can face either way. The caller expects du x dv, as for any other plane.
    const BRepAdaptor_Surface surface(face);
    gp_Pnt p;
    gp_Vec du, dv;
    surface.D1((surface.FirstUParameter() + surface.LastUParameter()) / 2, (surface.FirstVParameter() + surface.LastVParameter()) / 2, p, du, dv);
    gp_Ax3 at = plane.Position();
    if (!at.Direct()) at.ZReverse();
    if (du.Crossed(dv).Dot(at.Direction()) < 0) at.ZReverse(), at.XReverse();
    fill(record, gp_Pln(at));
  }
  else if (really.ClearStatus(), really.IsCylinder(recognition, cylinder)) fill(record, cylinder);
  else if (really.ClearStatus(), really.IsCone(recognition, cone)) fill(record, cone);
  else if (really.ClearStatus(), really.IsSphere(recognition, sphere)) fill(record, sphere);
  else return;
  record.flags |= recognized;
}

void recognize(const TopoDS_Edge& edge, EdgeRecord& record) {
  ShapeAnalysis_CanonicalRecognition really(edge);
  gp_Lin line;
  gp_Circ circle;
  if (really.IsLine(recognition, line)) fill(record, line);
  else if (really.ClearStatus(), really.IsCircle(recognition, circle)) fill(record, circle);
  else return;
  record.flags |= recognized;
}

bool only_lines_and_circles(const TopoDS_Face& face) {
  for (TopExp_Explorer it(face, TopAbs_EDGE); it.More(); it.Next()) {
    const TopoDS_Edge edge = TopoDS::Edge(it.Current());
    if (BRep_Tool::Degenerated(edge)) continue;
    const GeomAbs_CurveType type = BRepAdaptor_Curve(edge).GetType();
    if (type != GeomAbs_Line && type != GeomAbs_Circle) return false;
  }
  return true;
}

// How far a surface is stretched depends only on u if it is extruded, and only on v if it is turned. So its area is an
// integral along the outline. False if the outline has a large gap or the integral does not settle.
bool swept_area(const TopoDS_Face& face, bool turned, FaceRecord& record) {
  const BRepAdaptor_Surface surface(face);
  const gp_XY low(surface.FirstUParameter(), surface.FirstVParameter()), size = gp_XY(surface.LastUParameter(), surface.LastVParameter()) - low;
  const int along = turned ? 2 : 1, across = 3 - along;
  const auto stretch = [&](double at) {
    gp_Pnt p;
    gp_Vec du, dv;
    surface.D1(turned ? low.X() : at, turned ? at : low.Y(), p, du, dv);
    return du.Crossed(dv).Magnitude();
  };
  NCollection_Array1<double> bends(1, (turned ? surface.NbVIntervals(GeomAbs_CN) : surface.NbUIntervals(GeomAbs_CN)) + 1);
  turned ? surface.VIntervals(bends, GeomAbs_CN) : surface.UIntervals(bends, GeomAbs_CN);
  double area = 0, error = 0;
  gp_XYZ gap(0, 0, 0);
  for (TopExp_Explorer it(face, TopAbs_EDGE); it.More(); it.Next()) {
    const TopoDS_Edge edge = TopoDS::Edge(it.Current());
    if (edge.Orientation() != TopAbs_FORWARD && edge.Orientation() != TopAbs_REVERSED) continue;
    double from, to;
    const occ::handle<Geom2d_Curve> curve = BRep_Tool::CurveOnSurface(edge, face, from, to);
    if (curve.IsNull()) return false;
    const double sign = edge.Orientation() == TopAbs_REVERSED ? -1 : 1;
    const gp_XY a = curve->Value(from).XY() - low, b = curve->Value(to).XY() - low;
    gap += gp_XYZ((b - a).X() * size.Y(), (b - a).Y() * size.X(), b.X() * b.Y() - a.X() * a.Y()) * sign;
    // In parts from knot to knot of both curves, or a small bend between two of the points would be missed.
    const Geom2dAdaptor_Curve line(curve, from, to);
    NCollection_Array1<double> knots(1, line.NbIntervals(GeomAbs_CN) + 1);
    line.Intervals(knots, GeomAbs_CN);
    std::vector<double> parts(knots.begin(), knots.end());
    for (const double bend : bends)
      if (const double part = (bend - low.Coord(along) - a.Coord(along)) / (b - a).Coord(along); part > 0 && part < 1) parts.push_back(from + (to - from) * part);
    std::sort(parts.begin(), parts.end());
    const auto piece = [&](double t, double& value) {
      gp_Pnt2d at;
      gp_Vec2d step;
      line.D1(t, at, step);
      value = stretch(at.Coord(along)) * (at.Coord(across) - low.Coord(across)) * step.Coord(along);
      return true;
    };
    struct { decltype(piece)& Value; } function{piece};
    for (size_t i = 1; i < parts.size(); i++) {
      const auto sum = MathInteg::Kronrod(function, parts[i - 1], parts[i], MathInteg::KronrodConfig(1e-8, 50));
      if (!sum.IsDone()) return false;
      area += sign * *sum.Value, error += *sum.AbsoluteError;
    }
  }
  const double off = (error + gap.Modulus() * stretch(low.Coord(along) + size.Coord(along) / 2)) / std::abs(area);
  if (!(off < 1e-3)) return false; // also if it is not a number
  if (off > 5e-6) record.flags |= rough_area;
  record.area = std::abs(area);
  return true;
}

// OCCT has a quick and a careful way, and neither says how good its answer is. Both are right for outlines of lines and
// circles, but not always on a sphere. For others, each can be off, but then they do not agree. Only on free-form
// surfaces they can be wrong together, and on extruded and turned ones they take too few points. See docs/BENCHMARKS.md.
void measure_area(const TopoDS_Face& face, GeomAbs_SurfaceType type, FaceRecord& record) {
  if (const bool turned = type == GeomAbs_SurfaceOfRevolution; turned || type == GeomAbs_SurfaceOfExtrusion) {
    if (swept_area(face, turned, record)) return;
    record.flags |= rough_area;
  }
  const bool simple = only_lines_and_circles(face);
  const bool free_form = type == GeomAbs_BezierSurface || type == GeomAbs_BSplineSurface || type >= GeomAbs_OffsetSurface;
  if (simple || !free_form) {
    GProp_GProps quick;
    BRepGProp::SurfaceProperties(face, quick);
    record.area = std::abs(quick.Mass());
    if (simple && type != GeomAbs_Sphere) return;
  }
  GProp_GProps careful; // a smaller tolerance costs up to a quarter of the loading time
  BRepGProp::SurfaceProperties(face, careful, 1e-3);
  const double area = std::abs(careful.Mass());
  if ((simple || !free_form) && std::abs(area - record.area) <= 1e-5 * area) return;
  record.flags |= rough_area;
  record.area = area;
}

void describe(const TopoDS_Face& face, FaceRecord& record) {
  const BRepAdaptor_Surface surface(face);
  switch (surface.GetType()) {
    case GeomAbs_Plane: fill(record, surface.Plane()); break;
    case GeomAbs_Cylinder: fill(record, surface.Cylinder()); break;
    case GeomAbs_Cone: fill(record, surface.Cone()); break;
    case GeomAbs_Sphere: fill(record, surface.Sphere()); break;
    case GeomAbs_Torus: fill(record, surface.Torus()); break;
    default: attempt([&] { recognize(face, record); });
  }
  measure_area(face, surface.GetType(), record);
  if (Precision::IsInfinite(record.area)) record.flags |= bad_geometry, record.area = 0; // a surface without an end
}

void describe(const TopoDS_Edge& edge, EdgeRecord& record) {
  const BRepAdaptor_Curve curve(edge);
  record.length = GCPnts_AbscissaPoint::Length(curve, 1e-7); // without a tolerance, ellipses are up to 0.01 % off
  set(record.start, curve.Value(curve.FirstParameter()));
  set(record.end, curve.Value(curve.LastParameter()));
  switch (curve.GetType()) {
    case GeomAbs_Line: fill(record, curve.Line()); break;
    case GeomAbs_Circle: fill(record, curve.Circle()); break;
    default: attempt([&] { recognize(edge, record); });
  }
}

// From its points, if the curve itself cannot be used.
void describe_or_guess(const TopoDS_Edge& edge, const std::vector<gp_Pnt>& points, EdgeRecord& record) {
  if (attempt([&] { describe(edge, record); })) return;
  record = {0, record.first_point, record.point_count, approximate};
  for (size_t i = record.first_point + 1; i < points.size(); i++) record.length += points[i].Distance(points[i - 1]);
  if (record.length > 0) set(record.start, points[record.first_point]), set(record.end, points.back());
}

// Asks the surface, because the face also looks at its triangles, if it has any. Numbers must not depend on that.
bool visible(const TopoDS_Edge& edge, const TopoDS_Face& face) {
  TopLoc_Location place;
  const occ::handle<Geom_Surface>& surface = BRep_Tool::Surface(face, place);
  return !BRep_Tool::Degenerated(edge) && !(surface.IsNull() ? BRep_Tool::IsClosed(edge, face) : BRep_Tool::IsClosed(edge, surface, place));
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

Numbered number(const TopoDS_Shape& body) {
  Numbered found;
  TopExp::MapShapes(body, TopAbs_FACE, found.faces);
  for (const TopoDS_Shape& face : found.faces)
    for (TopExp_Explorer it(face, TopAbs_EDGE); it.More(); it.Next())
      if (visible(TopoDS::Edge(it.Current()), TopoDS::Face(face))) found.edges.Add(it.Current());
  return found;
}

static std::vector<char> assemble(int index, Stage stage, const std::vector<FaceRecord>& faces, const std::vector<EdgeRecord>& edges,
                                  const std::vector<gp_Pnt>& points, const std::vector<float>& normals, const std::vector<gp_Pnt>& edge_points,
                                  const std::vector<uint32_t>& indices, const std::vector<uint32_t>& face_edges, const Bnd_Box& box) {
  std::vector<char> result;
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
  if (stage == Stage::fine && !box.IsVoid()) set(header.low, box.CornerMin()), set(header.high, box.CornerMax());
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

std::vector<char> pack(int index, const Body& body, Stage stage) {
  std::vector<gp_Pnt> points;
  std::vector<float> normals, positions, line;
  std::vector<uint32_t> indices, face_edges;
  std::vector<FaceRecord> faces;
  std::vector<EdgeRecord> edges;
  std::vector<gp_Pnt> edge_points;

  const auto [face_map, edge_map] = number(body.shape);
  for (const TopoDS_Shape& shape : face_map) {
    const TopoDS_Face face = TopoDS::Face(shape);
    FaceRecord record{};
    record.first_index = uint32_t(indices.size());
    record.first_edge = uint32_t(face_edges.size());
    if (const auto color = body.face_colors.find(face.TShape().get()); color != body.face_colors.end())
      record.color = rgba8(color->second);
    const bool flipped = face.Orientation() == TopAbs_REVERSED;
    if (flipped) record.flags |= reversed;
    if (body.bad_faces.contains(face.TShape().get())) record.flags |= failed | bad_geometry;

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
      if (!visible(edge, face)) continue;
      const int id = edge_map.FindIndex(edge);
      face_edges.push_back(uint32_t(id - 1));
      if (id <= int(edges.size())) continue; // seen before, at another face
      EdgeRecord line_record{};
      line_record.first_point = uint32_t(edge_points.size());
      occ::handle<Poly_PolygonOnTriangulation> polygon;
      occ::handle<Poly_Triangulation> beside; // of any face at this edge, as this one may have failed
      TopLoc_Location place;
      BRep_Tool::PolygonOnTriangulation(edge, polygon, beside, place);
      for (int i = 1; !polygon.IsNull() && i <= polygon->NbNodes(); i++)
        edge_points.push_back(beside->Node(polygon->Node(i)).Transformed(place.Transformation()));
      line_record.point_count = uint32_t(edge_points.size()) - line_record.first_point;
      if (stage == Stage::fine) describe_or_guess(edge, edge_points, line_record);
      edges.push_back(line_record);
    }
    record.edge_count = uint32_t(face_edges.size()) - record.first_edge;
    if (triangles_only(face) || (stage == Stage::fine && !attempt([&] { describe(face, record); }))) {
      record.flags |= approximate;
      record.kind = 0, record.area = 0;
      for (size_t i = record.first_index; i < indices.size(); i += 3)
        record.area += gp_Vec(points[indices[i]], points[indices[i + 1]]).Crossed(gp_Vec(points[indices[i]], points[indices[i + 2]])).Magnitude() / 2;
    }
    faces.push_back(record);
  }
  FaceRecord lost{};
  lost.flags = failed | bad_geometry, lost.first_index = uint32_t(indices.size()), lost.first_edge = uint32_t(face_edges.size());
  faces.insert(faces.end(), body.lost_faces, lost);

  return assemble(index, stage, faces, edges, points, normals, edge_points, indices, face_edges, body.box);
}

std::vector<char> pack(int index, const ShapeMap& lines, const std::vector<TopoDS_Face>& faces, const gp_Pln& plane, double allowed_error, Stage stage) {
  std::vector<EdgeRecord> edges;
  std::vector<gp_Pnt> points;
  for (const TopoDS_Shape& shape : lines) {
    const TopoDS_Edge line = TopoDS::Edge(shape);
    EdgeRecord record{};
    record.first_point = uint32_t(points.size());
    const BRepAdaptor_Curve curve(line);
    const GCPnts_TangentialDeflection walk(curve, 0.1, allowed_error);
    for (int i = 1; i <= walk.NbPoints(); i++) points.push_back(walk.Value(i));
    record.point_count = uint32_t(points.size()) - record.first_point;
    describe_or_guess(line, points, record);
    // Where two curved surfaces meet, OCCT can only follow the line from point to point.
    if (curve.GetType() >= GeomAbs_BezierCurve && !(record.flags & recognized)) record.flags |= approximate;
    edges.push_back(record);
  }
  std::vector<FaceRecord> records;
  std::vector<gp_Pnt> corners;
  std::vector<float> normals;
  std::vector<uint32_t> indices, face_edges;
  const gp_Dir up = plane.Axis().Direction();
  for (const TopoDS_Face& face : faces) {
    FaceRecord record{};
    record.first_index = uint32_t(indices.size()), record.first_edge = uint32_t(face_edges.size());
    fill(record, plane);
    if (!attempt([&] { measure_area(face, GeomAbs_Plane, record); })) record.flags |= failed | bad_geometry, record.area = 0;
    for (TopExp_Explorer it(face, TopAbs_EDGE); it.More(); it.Next())
      if (const int line = lines.FindIndex(it.Current())) {
        face_edges.push_back(uint32_t(line - 1));
        // Where a line is only close to the real one, so is the area.
        if (edges[line - 1].flags & (approximate | recognized)) record.flags |= rough_area;
      }
    record.edge_count = uint32_t(face_edges.size()) - record.first_edge;
    TopLoc_Location location;
    occ::handle<Poly_Triangulation> mesh;
    if (attempt([&] { BRepMesh_IncrementalMesh(face, allowed_error, false, 0.1); })) mesh = BRep_Tool::Triangulation(face, location);
    const uint32_t first = uint32_t(corners.size());
    for (int i = 1; !mesh.IsNull() && i <= mesh->NbNodes(); i++) {
      corners.push_back(mesh->Node(i).Transformed(location.Transformation()));
      normals.insert(normals.end(), {float(up.X()), float(up.Y()), float(up.Z())});
    }
    for (int i = 1; !mesh.IsNull() && i <= mesh->NbTriangles(); i++) {
      int a, b, c;
      mesh->Triangle(i).Get(a, b, c);
      indices.insert(indices.end(), {first + a - 1, first + b - 1, first + c - 1});
    }
    record.index_count = uint32_t(indices.size()) - record.first_index;
    if (record.index_count == 0) record.flags |= failed | bad_geometry; // OCCT can find an outline and no triangles for it
    records.push_back(record);
  }
  return assemble(index, stage, records, edges, corners, normals, points, indices, face_edges, {});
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
  out += ",\"stated\":[";
  comma = "";
  for (const Stated& s : f.stated) {
    out += std::string(comma) + "{\"of\":" + quoted(s.of) + ",\"name\":" + quoted(s.name) + ",\"value\":" + quoted(s.value) + ",\"bodies\":[";
    for (size_t i = 0; i < s.bodies.size(); i++) out += (i ? "," : "") + std::to_string(s.bodies[i]);
    out += "]}";
    comma = ",";
  }
  out += "]},\"missing_parts\":" + std::to_string(model.missing_parts) + ",\"unplaced_parts\":" + std::to_string(model.unplaced_parts) +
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
