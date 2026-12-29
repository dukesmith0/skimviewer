#include "exact.h"
#include "process.h"
#include "send.h"

#include <BOPAlgo_PaveFiller.hxx>
#include <BOPAlgo_Tools.hxx>
#include <BOPDS_DS.hxx>
#include <BOPTools_AlgoTools3D.hxx>
#include <BRepAdaptor_Curve.hxx>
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

struct Plane {
  gp_Pln at;
  double beside; // what is nearer than this lies in it
};

// Written "0,0,1,10,0.0001". OCCT itself takes 1e-7 mm for nothing.
Plane plane_of(const wchar_t* text) {
  double a, b, c, d, beside = 0;
  if (std::swscanf(text, L"%lf,%lf,%lf,%lf,%lf", &a, &b, &c, &d, &beside) < 4) throw std::runtime_error("a plane needs four numbers");
  return {gp_Pln(a, b, c, -d), std::max(beside, Precision::Confusion())};
}

// What a plane makes of a body: every area with material on both sides of the plane, and the lines around them.
struct Cut {
  ShapeMap lines;
  std::vector<TopoDS_Face> faces;
};

// The flat faces of the body that lie in the plane, which is moved to the nearest one: OCCT only sees up to 1e-7.
std::vector<TopoDS_Face> level(const TopoDS_Shape& body, gp_Pln& plane, double beside) {
  std::vector<TopoDS_Face> found;
  double nearest = beside;
  for (TopExp_Explorer it(body, TopAbs_FACE); it.More(); it.Next()) {
    const TopoDS_Face face = TopoDS::Face(it.Current());
    const GeomLib_IsPlanarSurface flat(BRep_Tool::Surface(face), beside); // also if it is written as a spline
    if (!flat.IsPlanar() || !flat.Plan().Axis().IsParallel(plane.Axis(), 1e-6)) continue;
    const double away = gp_Vec(plane.Location(), flat.Plan().Location()) * gp_Vec(plane.Axis().Direction());
    if (std::abs(away) >= beside) continue;
    found.push_back(face);
    if (std::abs(away) < std::abs(nearest)) nearest = away;
  }
  if (!found.empty()) plane.Translate(gp_Vec(plane.Axis().Direction()) * nearest);
  return found;
}

// The lines where a face runs through the plane, so that material and air take turns there. Not those where a round
// face only touches it, and not the edges of the body: there, both faces can be on the same side.
ShapeMap passing(BRepAlgoAPI_Section& section, const gp_Dir& up) {
  ShapeMap found;
  const BOPDS_PDS all = section.DSFiller()->PDS();
  for (const BOPDS_InterfFF& pair : all->InterfFF())
    for (const BOPDS_Curve& curve : pair.Curves())
      for (const occ::handle<BOPDS_PaveBlock>& piece : curve.PaveBlocks()) {
        if (!piece->HasEdge() || piece->OriginalEdge() >= 0) continue;
        const TopoDS_Edge line = TopoDS::Edge(all->Shape(piece->Edge()));
        const BRepAdaptor_Curve along(line);
        const occ::handle<Geom_Surface> surface = BRep_Tool::Surface(TopoDS::Face(all->Shape(pair.Index1())));
        const GeomAPI_ProjectPointOnSurf place(along.Value((along.FirstParameter() + along.LastParameter()) / 2), surface);
        if (place.NbPoints() == 0) continue;
        double u, v;
        gp_Dir normal;
        place.LowerDistanceParameters(u, v);
        if (GeomLib::NormEstim(surface, gp_Pnt2d(u, v), Precision::Confusion(), normal) <= 1 && !normal.IsParallel(up, 0.01)) found.Add(line);
      }
  return found;
}

TopoDS_Shape faces_of(const TopoDS_Shape& shape);
std::optional<bool> inside(const std::vector<gp_Pnt>& points, const TopoDS_Shape& solid, const TopoDS_Shape& faces);

// OCCT finds every area that the lines enclose, also the air in a hole, and the faces that lie in the plane. What is on the
// two sides of the plane is asked at the distance `beside`.
Cut filled(const TopoDS_Shape& body, const gp_Pln& plane, double beside, const std::vector<TopoDS_Face>& flush, const ShapeMap& lines, const ShapeMap& passing) {
  if (lines.IsEmpty()) return {};
  TopoDS_Compound all;
  BRep_Builder().MakeCompound(all);
  for (const TopoDS_Shape& line : lines) BRep_Builder().Add(all, line);
  TopoDS_Shape wires, areas;
  if (BOPAlgo_Tools::EdgesToWires(all, wires, true) != 0 || !BOPAlgo_Tools::WiresToFaces(wires, areas)) throw std::runtime_error("the lines of this cut do not close");
  ShapeMap faces;
  TopExp::MapShapes(areas, TopAbs_FACE, faces);
  NCollection_IndexedDataMap<TopoDS_Shape, NCollection_List<TopoDS_Shape>, TopTools_ShapeMapHasher> sides;
  TopExp::MapShapesAndUniqueAncestors(areas, TopAbs_EDGE, TopAbs_FACE, sides);
  enum { unknown = -1, air, material, face }; // a face that lies in the plane has material on one side only
  std::vector<int> what(faces.Extent(), unknown);
  const occ::handle<IntTools_Context> context = new IntTools_Context;
  const auto middle = [&](int i) {
    gp_Pnt point;
    gp_Pnt2d unused;
    return BOPTools_AlgoTools3D::PointInFace(TopoDS::Face(faces(i + 1)), point, unused, context) == 0 ? std::optional(point) : std::nullopt;
  };
  for (int i = 0; i < faces.Extent() && !flush.empty(); i++)
    if (const auto point = middle(i))
      for (const TopoDS_Face& one : flush)
        if (context->IsValidPointForFace(*point, one, beside)) what[i] = face;
  // Where a face runs through the plane, what else borders on the outside is material, and then material and air take turns.
  for (int i = 1; i <= sides.Extent(); i++)
    if (int& one = what[faces.FindIndex(sides(i).First()) - 1]; sides(i).Extent() == 1 && one == unknown && passing.Contains(sides.FindKey(i))) one = material;
  const auto in = [](BRepClass3d_SolidClassifier& solid, const gp_Pnt& point, const gp_Vec& way) {
    solid.Perform(point.Translated(way), Precision::Confusion());
    return solid.State() == TopAbs_IN;
  };
  const gp_Vec up = gp_Vec(plane.Axis().Direction()) * beside;
  for (bool more = true; more;) {
    more = false;
    for (int i = 1; i <= sides.Extent(); i++) {
      int& one = what[faces.FindIndex(sides(i).First()) - 1];
      int& other = what[faces.FindIndex(sides(i).Last()) - 1];
      if (sides(i).Extent() != 2 || one == face || other == face || (one == unknown) == (other == unknown) || !passing.Contains(sides.FindKey(i))) continue;
      const int known = std::max(one, other);
      (one == unknown ? one : other) = known == air ? material : air, more = true;
    }
  }
  // One side alone would be a face. OCCT can be wrong beside a ring, but hardly on both sides.
  const auto look = [&](const gp_Pnt& point) -> int {
    const auto above = inside({point.Translated(up)}, body, faces_of(body)), below = inside({point.Translated(-up)}, body, faces_of(body));
    return !above || !below ? unknown : *above && *below ? material : air;
  };
  // Two faces can share a line, such as those of a bore that touches the outside from within, and then air borders on air. Its
  // other lines contradict that. So look at the areas beside a line that does not fit. Their neighbors follow from them, and are
  // looked at themselves if that does not fit either.
  enum { untouched, followed, seen, unclear };
  std::vector<int> how(what.size(), untouched);
  for (bool more = true; more;) {
    more = false;
    for (int i = 1; i <= sides.Extent(); i++) {
      const int one = faces.FindIndex(sides(i).First()) - 1, other = faces.FindIndex(sides(i).Last()) - 1;
      if (what[one] == face || what[one] == unknown || what[one] != (one == other ? int(air) : what[other]) || !passing.Contains(sides.FindKey(i))) continue;
      if (std::min(how[one], how[other]) == untouched && std::max(how[one], how[other]) == seen) {
        const int next = how[one] == seen ? other : one;
        what[next] = what[next] == air ? material : air, how[next] = followed, more = true;
        continue;
      }
      for (const int area : {one, other}) {
        if (how[area] >= seen) continue;
        const auto point = middle(area);
        const int is = point ? look(*point) : unknown;
        if (is != unknown) what[area] = is;
        how[area] = is == unknown ? unclear : seen, more = true;
      }
    }
  }
  // OCCT is asked about each of the others, and nothing follows from its answers, so that a wrong one stays alone. A plate
  // can have a thousand pins.
  std::vector<std::pair<size_t, gp_Pnt>> open;
  for (size_t i = 0; i < what.size(); i++)
    if (what[i] == unknown) {
      const auto point = middle(int(i));
      if (!point) throw std::runtime_error("an area of this cut could not be worked out");
      open.push_back({i, *point});
    }
  const int threads = std::min(int(open.size()), std::max(1, int(std::thread::hardware_concurrency())));
  parallel_for(threads, threads, [&](int first) {
    BRepClass3d_SolidClassifier solid(body); // cannot be shared
    for (size_t i = first; i < open.size(); i += threads)
      if (const bool above = in(solid, open[i].second, up); above == in(solid, open[i].second, -up)) what[open[i].first] = above ? material : air;
  });
  for (const auto& [i, point] : open)
    if (what[i] == unknown && (what[i] = look(point)) == unknown) throw std::runtime_error("an area of this cut could not be worked out");
  Cut found;
  std::optional<BRepClass3d_SolidClassifier> solid;
  for (int i = 0; i < faces.Extent(); i++)
    if (what[i] == material) found.faces.push_back(TopoDS::Face(faces(i + 1)));
  for (const TopoDS_Shape& line : lines) {
    const int at = sides.FindIndex(line);
    int borders = 0;
    if (at == 0) { // around nothing: a round face touches the plane here, or something is missing
      const BRepAdaptor_Curve curve(TopoDS::Edge(line));
      gp_Pnt point;
      gp_Vec along;
      curve.D1((curve.FirstParameter() + curve.LastParameter()) / 2, point, along);
      const gp_Vec across = along.Crossed(up).Magnitude() > 0 ? along.Crossed(up).Normalized() * beside : gp_Vec();
      if (!solid) solid.emplace(body);
      borders = in(*solid, point, across) != in(*solid, point, -across);
    } else
      for (const TopoDS_Shape& area : sides(at)) borders += what[faces.FindIndex(area) - 1] == material;
    if (borders == 1) found.lines.Add(line);
  }
  return found;
}

Cut cut(const TopoDS_Shape& body, Plane plane) {
  for (TopExp_Explorer it(body, TopAbs_FACE); it.More(); it.Next())
    if (triangles_only(TopoDS::Face(it.Current()))) throw std::runtime_error("this body has faces that are only triangles"); // Open CASCADE would crash
  const std::vector<TopoDS_Face> flush = level(body, plane.at, plane.beside);
  BRepAlgoAPI_Section section(body, plane.at, false);
  section.Approximation(true);
  section.SetRunParallel(true);
  section.Build();
  if (!section.IsDone()) throw std::runtime_error("the outline of this cut could not be worked out");
  Cut found;
  TopExp::MapShapes(section.Shape(), TopAbs_EDGE, found.lines);
  // Or else the lines are still worth something.
  attempt([&] { found = filled(body, plane.at, std::max(1e-4, 3 * plane.beside), flush, found.lines, passing(section, plane.at.Axis().Direction())); });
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
      const Cut found = cut(bodies[body], plane_of(item.c_str() + plane + 1));
      if (kind == L'c' && index < unsigned(found.lines.Extent())) return found.lines(int(index) + 1);
      if (kind == L's' && index < found.faces.size()) return found.faces[index];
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
    const auto within = [&](const gp_Pnt& first, const TopoDS_Shape& it, const TopoDS_Shape& other, const TopoDS_Shape& faces) {
      return other.ShapeType() == TopAbs_SOLID ? inside(some(first, it), other, faces) : std::optional(false); // nothing is in a shell
    };
    const std::optional<bool> a_in_b = within(p, a, b, faces_b), b_in_a = within(q, b, a, faces_a);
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
      const Plane plane = plane_of(cuts[i].c_str() + at + 1);
      const Cut found = cut(bodies[body], plane);
      outline = pack(int(i), found.lines, found.faces, plane.at, std::max(std::sqrt(box.SquareExtent()) * 0.0002, 1e-6), Stage::fine);
    });
    send(Record::body, good ? outline : pack(int(i), {}, {}, {}, 1, Stage::preview));
  }
}
