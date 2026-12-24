#include "exact.h"
#include "send.h"

#include <BRepAlgoAPI_Section.hxx>
#include <BRepBndLib.hxx>
#include <BRepBuilderAPI_MakeVertex.hxx>
#include <BRepBuilderAPI_Transform.hxx>
#include <BRepExtrema_DistShapeShape.hxx>
#include <BRep_Builder.hxx>
#include <BRep_Tool.hxx>
#include <BinTools.hxx>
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

namespace {

std::vector<TopoDS_Shape> read(const std::filesystem::path& exact) {
  std::ifstream file(exact, std::ios::binary);
  if (!file) throw std::runtime_error("the exact geometry is no longer there. Open the file again");
  TopoDS_Shape all;
  if (!attempt([&] { BinTools::Read(all, file); }) || all.IsNull()) throw std::runtime_error("the exact geometry cannot be read. Open the file again");
  std::vector<TopoDS_Shape> bodies;
  for (TopoDS_Iterator it(all); it.More(); it.Next()) bodies.push_back(it.Value());
  return bodies;
}

// The curves where a plane, written "0,0,1,10", cuts a body.
std::vector<TopoDS_Edge> cut(const TopoDS_Shape& body, const wchar_t* plane) {
  double a, b, c, d;
  if (std::swscanf(plane, L"%lf,%lf,%lf,%lf", &a, &b, &c, &d) != 4) throw std::runtime_error("a plane needs four numbers");
  BRepAlgoAPI_Section section(body, gp_Pln(a, b, c, -d), false);
  section.Approximation(true);
  section.SetRunParallel(true);
  section.Build();
  if (!section.IsDone()) throw std::runtime_error("the outline of this cut could not be worked out");
  ShapeMap found;
  TopExp::MapShapes(section.Shape(), TopAbs_EDGE, found);
  std::vector<TopoDS_Edge> lines;
  for (const TopoDS_Shape& line : found) lines.push_back(TopoDS::Edge(line));
  return lines;
}

TopoDS_Shape find(const std::vector<TopoDS_Shape>& bodies, const std::wstring& item) {
  gp_XYZ p;
  if (std::swscanf(item.c_str(), L"p%lf,%lf,%lf", &p.ChangeCoord(1), &p.ChangeCoord(2), &p.ChangeCoord(3)) == 3)
    return BRepBuilderAPI_MakeVertex(gp_Pnt(p)).Vertex();
  wchar_t kind = 0;
  unsigned body = 0, index = 0;
  const int read = std::swscanf(item.c_str(), L"%c%u.%u", &kind, &body, &index);
  if (read >= 2 && body < bodies.size()) {
    if (const size_t plane = item.find(L':'); kind == L'c' && read == 3 && plane != std::wstring::npos) {
      const std::vector<TopoDS_Edge> lines = cut(bodies[body], item.c_str() + plane + 1);
      if (index < lines.size()) return lines[index];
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

} // namespace

std::string distance(const std::filesystem::path& exact, const std::wstring& first, const std::wstring& second, const std::wstring& place) {
  const std::vector<TopoDS_Shape> bodies = read(exact);
  const TopoDS_Shape a = find(bodies, first), b = BRepBuilderAPI_Transform(find(bodies, second), placement(place)).Shape();
  BRepExtrema_DistShapeShape nearest;
  nearest.SetMultiThread(true);
  nearest.LoadS1(a);
  nearest.LoadS2(b);
  if (!nearest.Perform() || nearest.NbSolution() == 0) throw std::runtime_error("the distance could not be worked out");
  double value = nearest.Value();
  gp_Pnt p = nearest.PointOnShape1(1), q = nearest.PointOnShape2(1);
  if (value > 0)
    if (const auto both = crossing(a, b)) {
      // With loose tolerances, shapes that are only near each other cross too. But no point is on both of them.
      const TopoDS_Shape point = BRepBuilderAPI_MakeVertex(*both).Vertex();
      if (BRepExtrema_DistShapeShape(point, a).Value() + BRepExtrema_DistShapeShape(point, b).Value() < value / 2) value = 0, p = q = *both;
    }
  char line[400];
  std::snprintf(line, sizeof line, "{\"distance\":%.17g,\"points\":[[%.17g,%.17g,%.17g],[%.17g,%.17g,%.17g]]}", value, p.X(), p.Y(), p.Z(), q.X(), q.Y(), q.Z());
  return line;
}

void outlines(const std::filesystem::path& exact, const std::vector<std::wstring>& cuts) {
  const std::vector<TopoDS_Shape> bodies = read(exact);
  for (size_t i = 0; i < cuts.size(); i++) {
    std::vector<char> outline;
    const bool good = attempt([&] {
      const size_t body = std::stoul(cuts[i]), plane = cuts[i].find(L':');
      if (body >= bodies.size() || plane == std::wstring::npos) throw std::runtime_error("there is no such body");
      Bnd_Box box;
      BRepBndLib::Add(bodies[body], box, false);
      outline = pack(int(i), cut(bodies[body], cuts[i].c_str() + plane + 1), std::sqrt(box.SquareExtent()) * 0.0002, Stage::fine);
    });
    send(Record::body, good ? outline : pack(int(i), {}, 1, Stage::preview));
  }
}
