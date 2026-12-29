#include "exact.h"
#include "process.h"
#include "send.h"

#include <BOPAlgo_Tools.hxx>
#include <BOPTools_AlgoTools3D.hxx>
#include <BRepAlgoAPI_Section.hxx>
#include <BRepBndLib.hxx>
#include <BRepBuilderAPI_MakeVertex.hxx>
#include <BRepBuilderAPI_Transform.hxx>
#include <BRepClass3d_SolidClassifier.hxx>
#include <BRepExtrema_DistShapeShape.hxx>
#include <BRepExtrema_TriangleSet.hxx>
#include <BRepGProp_Domain.hxx>
#include <BRepGProp_Face.hxx>
#include <BRepGProp_Sinert.hxx>
#include <BRepGProp_Vinert.hxx>
#include <BRepMesh_IncrementalMesh.hxx>
#include <BRepTools.hxx>
#include <BRep_Builder.hxx>
#include <BRep_Tool.hxx>
#include <BVH_PairDistance.hxx>
#include <BinTools.hxx>
#include <GeomAPI_ProjectPointOnSurf.hxx>
#include <GeomLib.hxx>
#include <GeomLib_IsPlanarSurface.hxx>
#include <IntTools_Context.hxx>
#include <Precision.hxx>
#include <TopExp.hxx>
#include <TopExp_Explorer.hxx>
#include <TopoDS.hxx>
#include <TopoDS_Iterator.hxx>
#include <gp_Pln.hxx>
#include <gp_Trsf.hxx>

#include <cmath>
#include <cstdio>
#include <cwchar>
#include <fstream>
#include <optional>
#include <stdexcept>
#include <thread>

namespace {

std::vector<TopoDS_Shape> read(const std::filesystem::path& exact) {
  std::ifstream file(exact, std::ios::binary);
  if (!file) throw std::runtime_error("the exact geometry is no longer there. Open the file again");
  TopoDS_Shape all;
  if (!attempt([&] { BinTools::Read(all, file); }) || !file || all.IsNull()) throw std::runtime_error("the exact geometry cannot be read. Open the file again");
  std::vector<TopoDS_Shape> bodies;
  for (TopoDS_Iterator it(all); it.More(); it.Next()) bodies.push_back(it.Value());
  return bodies;
}

// Written "0,0,1,10".
gp_Pln plane_of(const wchar_t* text) {
  double a, b, c, d;
  if (std::swscanf(text, L"%lf,%lf,%lf,%lf", &a, &b, &c, &d) != 4) throw std::runtime_error("a plane needs four numbers");
  return gp_Pln(a, b, c, -d);
}

// The curves where a plane cuts a body.
ShapeMap cut(const TopoDS_Shape& body, const gp_Pln& plane) {
  for (TopExp_Explorer it(body, TopAbs_FACE); it.More(); it.Next())
    if (triangles_only(TopoDS::Face(it.Current()))) throw std::runtime_error("this body has faces that are only triangles"); // Open CASCADE would crash
  BRepAlgoAPI_Section section(body, plane, false);
  section.Approximation(true);
  section.SetRunParallel(true);
  section.Build();
  if (!section.IsDone()) throw std::runtime_error("the outline of this cut could not be worked out");
  ShapeMap lines;
  TopExp::MapShapes(section.Shape(), TopAbs_EDGE, lines);
  return lines;
}

// Whether a flat face of the body lies in the plane.
bool touches(const TopoDS_Shape& body, const gp_Pln& plane) {
  for (TopExp_Explorer it(body, TopAbs_FACE); it.More(); it.Next()) {
    const GeomLib_IsPlanarSurface flat(BRep_Tool::Surface(TopoDS::Face(it.Current())), 1e-4); // also if it is written as a spline
    if (!flat.IsPlanar()) continue;
    const gp_Pln& other = flat.Plan();
    if (other.Axis().IsParallel(plane.Axis(), 1e-6) && plane.Distance(other.Location()) < 1e-4) return true;
  }
  return false;
}

// The faces that these curves make. OCCT finds every area that they enclose, also the air in a hole. But what borders on
// the outside is material, and across each line material and air take turns.
std::vector<TopoDS_Face> filled(const TopoDS_Shape& body, const gp_Pln& plane, const ShapeMap& lines) {
  TopoDS_Compound all;
  BRep_Builder().MakeCompound(all);
  for (const TopoDS_Shape& line : lines) BRep_Builder().Add(all, line);
  TopoDS_Shape wires, areas;
  if (lines.IsEmpty() || BOPAlgo_Tools::EdgesToWires(all, wires, true) != 0 || !BOPAlgo_Tools::WiresToFaces(wires, areas)) return {};
  ShapeMap faces;
  TopExp::MapShapes(areas, TopAbs_FACE, faces);
  NCollection_IndexedDataMap<TopoDS_Shape, NCollection_List<TopoDS_Shape>, TopTools_ShapeMapHasher> sides;
  TopExp::MapShapesAndUniqueAncestors(areas, TopAbs_EDGE, TopAbs_FACE, sides);
  std::vector<int> material(faces.Extent(), -1); // not known yet
  for (bool more = true; more;) {
    more = false;
    for (int i = 1; i <= sides.Extent(); i++) {
      int& one = material[faces.FindIndex(sides(i).First()) - 1];
      int& other = material[faces.FindIndex(sides(i).Last()) - 1];
      if (sides(i).Extent() == 1 && one < 0) one = 1, more = true;
      if (sides(i).Extent() == 2 && (one < 0) != (other < 0)) (one < 0 ? one : other) = 1 - std::max(one, other), more = true;
    }
  }
  // Not if a face lies in the plane, because the lines around it are there too. What counts then is what is just behind it.
  if (touches(body, plane)) {
    BRepClass3d_SolidClassifier inside(body);
    const occ::handle<IntTools_Context> context = new IntTools_Context;
    for (int i = 0; i < faces.Extent(); i++) {
      gp_Pnt point;
      gp_Pnt2d unused;
      if (BOPTools_AlgoTools3D::PointInFace(TopoDS::Face(faces(i + 1)), point, unused, context) != 0) continue;
      inside.Perform(point.Translated(gp_Vec(plane.Axis().Direction()) * -1e-4), Precision::Confusion());
      material[i] = inside.State() == TopAbs_IN;
    }
  }
  std::vector<TopoDS_Face> found;
  for (int i = 0; i < faces.Extent(); i++)
    if (material[i] == 1) found.push_back(TopoDS::Face(faces(i + 1)));
  return found;
}

TopoDS_Shape find(const std::vector<TopoDS_Shape>& bodies, const std::wstring& item) {
  gp_XYZ p;
  if (std::swscanf(item.c_str(), L"p%lf,%lf,%lf", &p.ChangeCoord(1), &p.ChangeCoord(2), &p.ChangeCoord(3)) == 3)
    return BRepBuilderAPI_MakeVertex(gp_Pnt(p)).Vertex();
  wchar_t kind = 0;
  unsigned body = 0, index = 0;
  const int read = std::swscanf(item.c_str(), L"%c%u.%u", &kind, &body, &index);
  if (read >= 2 && body < bodies.size()) {
    if (const size_t plane = item.find(L':'); (kind == L'c' || kind == L's') && read == 3 && plane != std::wstring::npos) {
      const gp_Pln where = plane_of(item.c_str() + plane + 1);
      const ShapeMap lines = cut(bodies[body], where);
      if (kind == L'c' && index < unsigned(lines.Extent())) return lines(int(index) + 1);
      if (kind == L's')
        if (const std::vector<TopoDS_Face> faces = filled(bodies[body], where, lines); index < faces.size()) return faces[index];
    }
    if (kind == L'b' && read == 2) return bodies[body];
    const Numbered numbered = number(bodies[body]);
    const ShapeMap& shapes = kind == L'f' ? numbered.faces : numbered.edges;
    if ((kind == L'f' || kind == L'e') && read == 3 && index < unsigned(shapes.Extent())) return shapes(int(index) + 1);
  }
  throw std::runtime_error("this face or edge has no exact geometry, so it cannot be measured");
}

gp_Trsf placement(const std::wstring& text) {
  double m[12];
  const wchar_t* at = text.c_str();
  for (double& v : m) {
    wchar_t* end = nullptr;
    v = std::wcstod(at, &end);
    if (end == at) throw std::runtime_error("a placement needs twelve numbers");
    at = *end ? end + 1 : end;
  }
  gp_Trsf t;
  t.SetValues(m[0], m[1], m[2], m[3], m[4], m[5], m[6], m[7], m[8], m[9], m[10], m[11]);
  // STEP can make a part larger and mirror it. Without rounding errors, OCCT sees when it does neither.
  if (std::abs(std::abs(t.ScaleFactor()) - 1) < 1e-9) t.SetScaleFactor(t.IsNegative() ? -1 : 1);
  return t;
}

// OCCT compares corners, edges and the places where surfaces run parallel. So it does not notice when two faces
// cross without any edge near, like two balls.
std::optional<gp_Pnt> crossing(const TopoDS_Shape& a, const TopoDS_Shape& b) {
  Bnd_Box box_a, box_b;
  BRepBndLib::Add(a, box_a, false);
  BRepBndLib::Add(b, box_b, false);
  if (box_a.IsOut(box_b)) return {};
  BRepAlgoAPI_Section section(a, b, false);
  section.SetRunParallel(true);
  section.Build();
  if (!section.IsDone()) return {};
  const TopExp_Explorer corner(section.Shape(), TopAbs_VERTEX);
  return corner.More() ? std::optional(BRep_Tool::Pnt(TopoDS::Vertex(corner.Current()))) : std::nullopt;
}

// The closest points of two sets of triangles.
struct Triangles : BVH_PairDistance<double, 3, BRepExtrema_TriangleSet> {
  BVH_Vec3d at;
  bool Accept(const int i, const int j) override {
    BVH_Vec3d a[3], b[3], p, q;
    myBVHSet1->GetVertices(i, a[0], a[1], a[2]);
    myBVHSet2->GetVertices(j, b[0], b[1], b[2]);
    p = a[0];
    double now = HUGE_VAL, before;
    do {
      before = now;
      q = BVH_Tools<double, 3>::PointTriangleProjection(p, b[0], b[1], b[2]);
      p = BVH_Tools<double, 3>::PointTriangleProjection(q, a[0], a[1], a[2]);
      now = (p - q).SquareModulus();
    } while (now < before * 0.999);
    if (now >= myDistance) return false;
    myDistance = now, at = q;
    return true;
  }
};

// The faces of a shape. A shape without faces stays as it is.
TopoDS_Shape faces_of(const TopoDS_Shape& shape) {
  if (!TopExp_Explorer(shape, TopAbs_FACE).More()) return shape;
  TopoDS_Compound found;
  BRep_Builder().MakeCompound(found);
  for (TopExp_Explorer it(shape, TopAbs_FACE); it.More(); it.Next()) BRep_Builder().Add(found, it.Current());
  return found;
}

// Only those that can be closer to another shape than `limit`.
TopoDS_Shape nearby(const TopoDS_Shape& shape, const TopoDS_Shape& other, double limit) {
  if (!TopExp_Explorer(shape, TopAbs_FACE).More()) return shape;
  TopoDS_Compound found;
  BRep_Builder().MakeCompound(found);
  Bnd_Box there;
  BRepBndLib::Add(other, there, false);
  for (TopExp_Explorer it(shape, TopAbs_FACE); it.More(); it.Next()) {
    Bnd_Box here;
    BRepBndLib::Add(it.Current(), here, false);
    if (here.IsVoid() || here.IsOpen() || there.IsVoid() || there.IsOpen() || here.Distance(there) <= limit) BRep_Builder().Add(found, it.Current());
  }
  return found;
}

// The place on `b` where the triangles of the two are closest. Without flat faces: they are never what OCCT gets wrong,
// and one with many holes takes minutes.
std::optional<gp_Pnt> closest_triangles(const TopoDS_Shape& a, const TopoDS_Shape& b) {
  occ::handle<BRepExtrema_TriangleSet> sets[2];
  for (int i = 0; i < 2; i++) {
    NCollection_DynamicArray<TopoDS_Shape> curved;
    for (TopExp_Explorer it(i ? b : a, TopAbs_FACE); it.More(); it.Next()) {
      const TopoDS_Face face = TopoDS::Face(it.Current());
      if (triangles_only(face) || GeomLib_IsPlanarSurface(BRep_Tool::Surface(face), 1e-4).IsPlanar()) continue;
      BRepMesh_IncrementalMesh(face, 1e9, false, 0.3);
      curved.Append(face);
    }
    sets[i] = new BRepExtrema_TriangleSet(curved);
    BRepTools::Clean(i ? b : a); // or OCCT would take its boxes from these rough triangles
    if (sets[i]->Size() == 0) return {};
  }
  Triangles closest;
  closest.SetBVHSets(sets[0].get(), sets[1].get());
  closest.ComputeDistance();
  return gp_Pnt(closest.at.x(), closest.at.y(), closest.at.z());
}

// Whether every edge of a shell has a face on both sides, with the material on the same side of both.
bool closed(const TopoDS_Shape& body) {
  int shells = 0;
  for (TopExp_Explorer shell(body, TopAbs_SHELL); shell.More(); shell.Next(), shells++) {
    NCollection_DataMap<TopoDS_Shape, int, TopTools_ShapeMapHasher> sides;
    for (TopExp_Explorer it(shell.Current(), TopAbs_EDGE); it.More(); it.Next()) {
      const TopoDS_Edge edge = TopoDS::Edge(it.Current());
      const int side = edge.Orientation() == TopAbs_FORWARD ? 1 : edge.Orientation() == TopAbs_REVERSED ? -1 : 0;
      if (side == 0 || BRep_Tool::Degenerated(edge)) continue;
      if (int* both = sides.ChangeSeek(edge)) *both += side;
      else sides.Bind(edge, side);
    }
    for (const int both : sides)
      if (both != 0) return false;
  }
  const bool loose = TopExp_Explorer(body, TopAbs_FACE, TopAbs_SHELL).More();
  return !loose && (shells == 1 || (shells > 1 && TopExp_Explorer(body, TopAbs_SOLID).More()));
}

// Whether one of these points is inside a solid, or nothing if that is not sure. They belong to a body whose faces do not
// touch the solid, so all of them are inside or none. Not only by OCCT, which can take a point beside a turned ellipse for
// one inside: no face is between a point and the closest place to it, so the faces look at it there, or away from it.
// `faces` are those of the solid.
std::optional<bool> inside(const std::vector<gp_Pnt>& points, const TopoDS_Shape& solid, const TopoDS_Shape& faces) {
  if (solid.ShapeType() != TopAbs_SOLID) return false;
  Bnd_Box box;
  BRepBndLib::Add(faces, box, false);
  if (box.IsOut(points[0])) return false;
  if (!closed(solid)) return {};
  BRepExtrema_DistShapeShape closest;
  closest.LoadS2(faces);
  // More than 0 if the faces look at the first of the points for which this can be said, less if away. 0 if for none.
  const auto side = [&](const std::vector<gp_Pnt>& those, bool corners) {
    for (const gp_Pnt& point : those) {
      closest.LoadS1(BRepBuilderAPI_MakeVertex(point).Vertex());
      if (!closest.Perform() || (closest.SupportTypeShape2(1) == BRepExtrema_IsVertex && !corners)) continue;
      const gp_Pnt place = closest.PointOnShape2(1);
      gp_Vec sum;
      for (TopExp_Explorer it(faces, TopAbs_FACE); it.More(); it.Next()) {
        ShapeMap parts;
        TopExp::MapShapes(it.Current(), parts);
        if (!parts.Contains(closest.SupportOnShape2(1))) continue;
        const occ::handle<Geom_Surface> surface = BRep_Tool::Surface(TopoDS::Face(it.Current()));
        const GeomAPI_ProjectPointOnSurf found(place, surface);
        gp_Pnt2d at;
        gp_Dir normal;
        if (found.NbPoints() == 0) continue;
        found.LowerDistanceParameters(at.ChangeCoord().ChangeCoord(1), at.ChangeCoord().ChangeCoord(2));
        if (GeomLib::NormEstim(surface, at, Precision::Confusion(), normal) > 1) continue;
        sum += it.Current().Orientation() == TopAbs_REVERSED ? -gp_Vec(normal) : gp_Vec(normal);
      }
      const gp_Vec way(place, point);
      if (std::abs(sum * way) > 1e-3 * way.Magnitude()) return sum * way;
    }
    return 0.;
  };
  // Some solids are inside out, so compare with points that are outside.
  const gp_Pnt low = box.CornerMin(), high = box.CornerMax(), middle((low.XYZ() + high.XYZ()) / 2);
  std::vector<gp_Pnt> beyond(6, middle);
  for (int i = 0; i < 6; i++) beyond[i].SetCoord(i / 2 + 1, i % 2 ? high.Coord(i / 2 + 1) + 1 : low.Coord(i / 2 + 1) - 1);
  const double outside = side(beyond, false), here = side(points, false);
  if (here != 0 && outside != 0) return here * outside < 0;
  const bool in = BRepClass3d_SolidClassifier(solid, points[0], Precision::Confusion()).State() == TopAbs_IN;
  return side({points[0]}, true) * outside < 0 == in ? std::optional(in) : std::nullopt;
}

} // namespace

std::string masses(const std::filesystem::path& exact) {
  constexpr double care[] = {1e-6, 1e-9};
  struct Part {
    size_t body;
    TopoDS_Face face;
    GProp_GProps volume[2], area[2];
    bool good = false;
  };
  const std::vector<TopoDS_Shape> bodies = read(exact);
  std::vector<gp_Pnt> middles; // far from the origin, small bodies would lose digits
  std::vector<Part> parts;
  for (size_t b = 0; b < bodies.size(); b++) {
    Bnd_Box box;
    attempt([&] { BRepBndLib::Add(bodies[b], box, false); });
    middles.push_back(box.IsVoid() || box.IsOpen() ? gp_Pnt() : gp_Pnt((box.CornerMin().XYZ() + box.CornerMax().XYZ()) / 2));
    for (TopExp_Explorer it(bodies[b], TopAbs_FACE); it.More(); it.Next()) parts.push_back({b, TopoDS::Face(it.Current())});
  }
  parallel_for(int(parts.size()), std::max(1, int(std::thread::hardware_concurrency())), [&](int i) {
    Part& part = parts[i];
    if (part.face.Orientation() != TopAbs_FORWARD && part.face.Orientation() != TopAbs_REVERSED) return;
    part.good = attempt([&] {
      BRepGProp_Face face(part.face);
      for (int c = 0; c < 2; c++) {
        BRepGProp_Domain border(part.face), again(part.face); // a border can be walked along once
        part.volume[c] = BRepGProp_Vinert(face, border, middles[part.body], care[c]);
        part.area[c] = BRepGProp_Sinert(face, again, middles[part.body], care[c]);
      }
    });
  });
  std::string out;
  size_t next = 0;
  for (size_t b = 0; b < bodies.size(); b++) {
    bool good = true;
    GProp_GProps volume[2], area[2];
    for (int c = 0; c < 2; c++) volume[c] = area[c] = GProp_GProps(middles[b]);
    for (; next < parts.size() && parts[next].body == b; next++) {
      good &= parts[next].good;
      for (int c = 0; c < 2; c++) volume[c].Add(parts[next].volume[c]), area[c].Add(parts[next].area[c]);
    }
    const gp_Pnt p = volume[0].CentreOfMass(), q = volume[1].CentreOfMass();
    for (const double v : {volume[0].Mass(), volume[1].Mass(), area[0].Mass(), area[1].Mass(), p.SquareDistance(q)}) good &= std::isfinite(v);
    if (!good) { // JSON has no word for infinite
      out += ",null";
      continue;
    }
    char line[600];
    std::snprintf(line, sizeof line, ",{\"closed\":%s,\"volume\":[%.17g,%.17g],\"area\":[%.17g,%.17g],\"center\":[[%.17g,%.17g,%.17g],[%.17g,%.17g,%.17g]]}",
                  closed(bodies[b]) ? "true" : "false", volume[0].Mass(), volume[1].Mass(), area[0].Mass(), area[1].Mass(),
                  p.X(), p.Y(), p.Z(), q.X(), q.Y(), q.Z());
    out += line;
  }
  if (!out.empty()) out[0] = ' ';
  return "[" + out + "]";
}

std::string distance(const std::filesystem::path& exact, const std::wstring& first, const std::wstring& second, const std::wstring& place) {
  const std::vector<TopoDS_Shape> bodies = read(exact);
  const TopoDS_Shape a = find(bodies, first), b = BRepBuilderAPI_Transform(find(bodies, second), placement(place)).Shape();
  // Asks the faces and not the solid, because whether a point is inside takes long and is not always right.
  const TopoDS_Shape faces_a = faces_of(a), faces_b = faces_of(b);
  BRepExtrema_DistShapeShape nearest;
  nearest.SetMultiThread(true);
  nearest.LoadS1(faces_a);
  nearest.LoadS2(faces_b);
  if (!nearest.Perform() || nearest.NbSolution() == 0) throw std::runtime_error("the distance could not be worked out");
  double value = nearest.Value();
  gp_Pnt p = nearest.PointOnShape1(1), q = nearest.PointOnShape2(1);
  if (value > 0)
    if (const auto both = crossing(a, b)) {
      // With loose tolerances, shapes that are only near each other cross too. But no point is on both of them.
      const TopoDS_Shape point = BRepBuilderAPI_MakeVertex(*both).Vertex();
      if (BRepExtrema_DistShapeShape(point, faces_a).Value() + BRepExtrema_DistShapeShape(point, faces_b).Value() < value / 2) value = 0, p = q = *both;
    }
  bool sure = true;
  // On curved faces OCCT can miss the closest place, but not from a point. So go to and fro until it gets no smaller.
  if (value > 0 && a.ShapeType() != TopAbs_VERTEX && b.ShapeType() != TopAbs_VERTEX) {
    const TopoDS_Shape near_a = nearby(faces_a, b, value), near_b = nearby(faces_b, near_a, value);
    BRepExtrema_DistShapeShape back, forth;
    back.LoadS2(near_a);
    forth.LoadS2(near_b);
    const auto search = [&](gp_Pnt at) {
      gp_Pnt before = at;
      double now = HUGE_VAL, stride = 0;
      for (int round = 0; round < 200; round++) {
        back.LoadS1(BRepBuilderAPI_MakeVertex(at.Translated(gp_Vec(before, at) * stride)).Vertex());
        if (!back.Perform() || back.NbSolution() == 0) return false;
        forth.LoadS1(BRepBuilderAPI_MakeVertex(back.PointOnShape2(1)).Vertex());
        if (!forth.Perform() || forth.NbSolution() == 0) return false;
        if (forth.Value() < now - 1e-9) {
          now = forth.Value(), before = at, at = forth.PointOnShape2(1), stride = 2 * stride + 1; // ever further ahead
          if (now < value - 1e-9) value = now, p = forth.PointOnShape1(1), q = at;
        } else if (stride > 0) stride = 0;
        else return true;
      }
      return false;
    };
    sure = search(q);
    if (const auto other = closest_triangles(near_a, near_b)) sure &= search(*other); // it can be in another valley
  }
  if (value > 0) {
    const auto some = [](const gp_Pnt& first, const TopoDS_Shape& shape) {
      std::vector<gp_Pnt> points = {first};
      for (TopExp_Explorer it(shape, TopAbs_EDGE); it.More() && points.size() < 8; it.Next()) {
        double from, to;
        const auto curve = BRep_Tool::Curve(TopoDS::Edge(it.Current()), from, to);
        if (!curve.IsNull()) points.push_back(curve->Value((from + to) / 2));
      }
      return points;
    };
    const std::optional<bool> a_in_b = inside(some(p, a), b, faces_b), b_in_a = inside(some(q, b), a, faces_a);
    if (a_in_b.value_or(false)) value = 0, q = p;
    else if (b_in_a.value_or(false)) value = 0, p = q;
    else sure &= a_in_b.has_value() && b_in_a.has_value();
  }
  char line[400];
  std::snprintf(line, sizeof line, "{\"exact\":%s,\"distance\":%.17g,\"points\":[[%.17g,%.17g,%.17g],[%.17g,%.17g,%.17g]]}", sure ? "true" : "false", value, p.X(), p.Y(), p.Z(), q.X(), q.Y(), q.Z());
  return line;
}

void outlines(const std::filesystem::path& exact, const std::vector<std::wstring>& cuts) {
  const std::vector<TopoDS_Shape> bodies = read(exact);
  for (size_t i = 0; i < cuts.size(); i++) {
    std::vector<char> outline;
    const bool good = attempt([&] {
      const size_t body = std::stoul(cuts[i]), at = cuts[i].find(L':');
      if (body >= bodies.size() || at == std::wstring::npos) throw std::runtime_error("there is no such body");
      Bnd_Box box; // without the faces that have no end, or the outline would get very rough
      for (TopExp_Explorer it(bodies[body], TopAbs_FACE); it.More(); it.Next()) {
        Bnd_Box face;
        BRepBndLib::Add(it.Current(), face, false);
        if (!face.IsOpen()) box.Add(face);
      }
      const gp_Pln plane = plane_of(cuts[i].c_str() + at + 1);
      const ShapeMap lines = cut(bodies[body], plane);
      std::vector<TopoDS_Face> faces;
      if (!attempt([&] { faces = filled(bodies[body], plane, lines); })) faces.clear(); // the lines are still worth something
      outline = pack(int(i), lines, faces, plane, std::max(std::sqrt(box.SquareExtent()) * 0.0002, 1e-6), Stage::fine);
    });
    send(Record::body, good ? outline : pack(int(i), {}, {}, {}, 1, Stage::preview));
  }
}
