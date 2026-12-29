#include "reader.h"

#include <BRep_Builder.hxx>
#include <Geom_Axis2Placement.hxx>
#include <HeaderSection_FileDescription.hxx>
#include <HeaderSection_FileName.hxx>
#include <HeaderSection_FileSchema.hxx>
#include <Interface_EntityIterator.hxx>
#include <Interface_Graph.hxx>
#include <Interface_InterfaceModel.hxx>
#include <Quantity_Color.hxx>
#include <Quantity_ColorRGBA.hxx>
#include <STEPConstruct_RenderingProperties.hxx>
#include <STEPConstruct_Styles.hxx>
#include <STEPConstruct_UnitContext.hxx>
#include <STEPControl_Reader.hxx>
#include <StepBasic_Approval.hxx>
#include <StepBasic_ApprovalAssignment.hxx>
#include <StepBasic_ApprovalDateTime.hxx>
#include <StepBasic_ApprovalPersonOrganization.hxx>
#include <StepBasic_ApprovalRole.hxx>
#include <StepBasic_ApprovalStatus.hxx>
#include <StepBasic_CalendarDate.hxx>
#include <StepBasic_DateAndTime.hxx>
#include <StepBasic_DateAndTimeAssignment.hxx>
#include <StepBasic_DateAssignment.hxx>
#include <StepBasic_DateRole.hxx>
#include <StepBasic_DateTimeRole.hxx>
#include <StepBasic_DateTimeSelect.hxx>
#include <StepBasic_DerivedUnit.hxx>
#include <StepBasic_DerivedUnitElement.hxx>
#include <StepBasic_Document.hxx>
#include <StepBasic_LocalTime.hxx>
#include <StepBasic_MeasureWithUnit.hxx>
#include <StepBasic_NamedUnit.hxx>
#include <StepBasic_Organization.hxx>
#include <StepBasic_OrganizationAssignment.hxx>
#include <StepBasic_OrganizationRole.hxx>
#include <StepBasic_Person.hxx>
#include <StepBasic_PersonAndOrganization.hxx>
#include <StepBasic_PersonAndOrganizationAssignment.hxx>
#include <StepBasic_PersonAndOrganizationRole.hxx>
#include <StepBasic_PersonOrganizationSelect.hxx>
#include <StepBasic_Product.hxx>
#include <StepBasic_ProductDefinition.hxx>
#include <StepBasic_ProductDefinitionFormation.hxx>
#include <StepBasic_ProductDefinitionRelationship.hxx>
#include <StepBasic_ProductRelatedProductCategory.hxx>
#include <StepBasic_SecurityClassification.hxx>
#include <StepBasic_SecurityClassificationAssignment.hxx>
#include <StepBasic_SecurityClassificationLevel.hxx>
#include <StepBasic_SiUnit.hxx>
#include <StepBasic_Unit.hxx>
#include <StepData_Factors.hxx>
#include <StepData_StepModel.hxx>
#include <StepDimTol_Datum.hxx>
#include <StepDimTol_GeometricTolerance.hxx>
#include <StepGeom_Axis2Placement3d.hxx>
#include <StepGeom_CartesianPoint.hxx>
#include <StepGeom_CartesianTransformationOperator3d.hxx>
#include <StepGeom_Direction.hxx>
#include <StepGeom_GeomRepContextAndGlobUnitAssCtxAndGlobUncertaintyAssCtx.hxx>
#include <StepGeom_GeometricRepresentationContextAndGlobalUnitAssignedContext.hxx>
#include <StepRepr_DescriptiveRepresentationItem.hxx>
#include <StepRepr_GlobalUncertaintyAssignedContext.hxx>
#include <StepRepr_GlobalUnitAssignedContext.hxx>
#include <StepRepr_ItemDefinedTransformation.hxx>
#include <StepRepr_IntegerRepresentationItem.hxx>
#include <StepRepr_MappedItem.hxx>
#include <StepRepr_MeasureRepresentationItem.hxx>
#include <StepRepr_NextAssemblyUsageOccurrence.hxx>
#include <StepRepr_PropertyDefinitionRepresentation.hxx>
#include <StepRepr_RealRepresentationItem.hxx>
#include <StepRepr_ProductDefinitionShape.hxx>
#include <StepRepr_ShapeAspect.hxx>
#include <StepRepr_ShapeRepresentationRelationshipWithTransformation.hxx>
#include <StepShape_ClosedShell.hxx>
#include <StepShape_ConnectedFaceSet.hxx>
#include <StepShape_ContextDependentShapeRepresentation.hxx>
#include <StepShape_DimensionalLocation.hxx>
#include <StepShape_DimensionalSize.hxx>
#include <StepShape_EdgeLoop.hxx>
#include <StepShape_Face.hxx>
#include <StepShape_FaceBound.hxx>
#include <StepShape_FaceSurface.hxx>
#include <StepShape_ManifoldSolidBrep.hxx>
#include <StepShape_OpenShell.hxx>
#include <StepShape_OrientedFace.hxx>
#include <StepShape_ShapeDefinitionRepresentation.hxx>
#include <StepShape_ShapeRepresentation.hxx>
#include <StepToGeom.hxx>
#include <StepVisual_CameraModel.hxx>
#include <StepVisual_Colour.hxx>
#include <StepVisual_ContextDependentOverRidingStyledItem.hxx>
#include <StepVisual_Invisibility.hxx>
#include <StepVisual_OverRidingStyledItem.hxx>
#include <StepVisual_PresentationLayerAssignment.hxx>
#include <StepVisual_PresentationStyleByContext.hxx>
#include <StepVisual_StyledItem.hxx>
#include <StepVisual_TessellatedFace.hxx>
#include <StepVisual_TessellatedShell.hxx>
#include <StepVisual_TessellatedSolid.hxx>
#include <StepVisual_TextLiteral.hxx>
#include <TCollection_HAsciiString.hxx>
#include <TopExp_Explorer.hxx>
#include <TopTools_ShapeMapHasher.hxx>
#include <TopoDS_Compound.hxx>
#include <TransferBRep.hxx>
#include <gp_Ax2.hxx>
#include <gp_Ax3.hxx>
#include <gp_XYZ.hxx>
#include <Transfer_Binder.hxx>
#include <Transfer_TransientProcess.hxx>
#include <XSControl_TransferReader.hxx>
#include <XSControl_WorkSession.hxx>

#include <algorithm>
#include <chrono>
#include <cmath>
#include <cstdio>
#include <fstream>
#include <sstream>
#include <stdexcept>
#include <tuple>
#include <unordered_set>

namespace {

constexpr int max_depth = 200;
constexpr size_t max_nodes = 1'000'000; // a small file can nest assemblies into billions of parts

using Entity = const Standard_Transient*;
using Product = occ::handle<StepBasic_ProductDefinition>;
using Clock = std::chrono::steady_clock;

double ms_since(Clock::time_point start) {
  return std::chrono::duration<double, std::milli>(Clock::now() - start).count();
}

std::string text(const occ::handle<TCollection_HAsciiString>& s) {
  return !s.IsNull() && s->UsefullLength() > 0 ? s->ToCString() : "";
}

template <class T> occ::handle<T> as(const occ::handle<Standard_Transient>& e) {
  return occ::down_cast<T>(e);
}

template <class... T> bool is_any(const occ::handle<Standard_Transient>& e) {
  return (e->IsKind(STANDARD_TYPE(T)) || ...);
}

template <class... T> bool is_exactly(const occ::handle<Standard_Transient>& e) {
  return (e->IsInstance(STANDARD_TYPE(T)) || ...);
}

struct Units {
  StepData_Factors factors;
  double precision = 1e-4;
  bool stated = false; // the precision
};

struct Placed {
  Product child;
  std::string name;
  gp_Trsf transform;
  std::optional<Color> color;
  bool placed = false, hidden = false;
};

class Importer {
public:
  Importer(STEPControl_Reader& reader)
      : reader_(reader), model_(reader.StepModel()), graph_(reader.WS()->Graph()),
        transfer_(reader.WS()->TransferReader()->TransientProcess()) {}

  Model run() {
    index_assembly();
    transfer_shapes();
    read_styles();
    read_layers();
    read_hidden();
    read_header();
    for (const auto& root : roots_)
      walk({root, product_name(root), {}, {}, true}, -1, {}, {}, false, 0);
    if (out_.bodies.empty()) // no product structure at all: take whatever shapes the file has
      loose_shapes();
    read_stated();
    count_lost_faces();
    return std::move(out_);
  }

private:
  // One pass over the file. OCCT's own reader rescans all of an assembly's relationships for every
  // instance in it, which takes 20 s for 10,000 screws.
  void index_assembly() {
    std::unordered_set<Entity> used;
    std::vector<occ::handle<StepShape_ContextDependentShapeRepresentation>> placements;
    for (int i = 1; i <= model_->NbEntities(); i++) {
      const auto entity = model_->Value(i);
      if (entity->IsKind(STANDARD_TYPE(StepRepr_RepresentationItem))) { // geometry: nearly everything in a file
        if (!as<StepVisual_CameraModel>(entity).IsNull()) words_.push_back(entity);
        else if (entity->IsInstance(STANDARD_TYPE(StepVisual_TextLiteral))) texts_.push_back({{}, "note", text(as<StepVisual_TextLiteral>(entity)->Literal())});
        else if (entity->IsInstance(STANDARD_TYPE(StepGeom_CartesianTransformationOperator3d))) correct(as<StepGeom_CartesianTransformationOperator3d>(entity));
      } else if (auto pd = as<StepBasic_ProductDefinition>(entity)) {
        products_.push_back(pd);
        owner_.try_emplace(pd.get(), pd);
        if (const auto formation = pd->Formation(); !formation.IsNull()) {
          owner_.try_emplace(formation.get(), pd);
          owner_.try_emplace(formation->OfProduct().get(), pd);
        }
      } else if (auto use = as<StepRepr_NextAssemblyUsageOccurrence>(entity)) {
        if (use->RelatingProductDefinition().IsNull() || use->RelatedProductDefinition().IsNull())
          continue;
        used.insert(use->RelatedProductDefinition().get());
        std::string name = use->HasDescription() ? text(use->Description()) : "";
        if (name.empty()) name = text(use->Name());
        if (name.empty()) name = text(use->Id());
        auto& siblings = children_[use->RelatingProductDefinition().get()];
        use_[use.get()] = {use->RelatingProductDefinition().get(), siblings.size()};
        siblings.push_back({use->RelatedProductDefinition(), name, {}, {}, false});
      } else if (auto sdr = as<StepShape_ShapeDefinitionRepresentation>(entity)) {
        auto definition = sdr->Definition().PropertyDefinition();
        if (definition.IsNull() || sdr->UsedRepresentation().IsNull()) continue;
        if (auto product = definition->Definition().ProductDefinition(); !product.IsNull()) {
          product_of_.try_emplace(sdr->UsedRepresentation().get(), product.get());
          representation_of_.try_emplace(product.get(), sdr->UsedRepresentation());
        }
      } else if (auto placement = as<StepShape_ContextDependentShapeRepresentation>(entity)) {
        placements.push_back(placement);
      } else if (auto layer = as<StepVisual_PresentationLayerAssignment>(entity)) {
        layers_.push_back(layer);
      } else if (entity->IsInstance(STANDARD_TYPE(StepVisual_Invisibility))) { // and not the one that only counts in some view
        const auto list = as<StepVisual_Invisibility>(entity);
        for (int j = 1; !list->InvisibleItems().IsNull() && j <= list->NbInvisibleItems(); j++)
          if (const auto item = list->InvisibleItemsValue(j).Value(); !item.IsNull()) invisible_.push_back(item);
      } else if (auto property = as<StepRepr_PropertyDefinitionRepresentation>(entity)) {
        read_property(property);
      } else if (is_any<StepBasic_ApprovalAssignment, StepBasic_ApprovalDateTime, StepBasic_ApprovalPersonOrganization, StepBasic_SecurityClassificationAssignment,
                        StepBasic_DateAndTimeAssignment, StepBasic_DateAssignment, StepBasic_PersonAndOrganizationAssignment, StepBasic_OrganizationAssignment,
                        StepBasic_Document, StepBasic_ProductDefinitionFormation, StepBasic_ProductRelatedProductCategory>(entity)) {
        words_.push_back(entity);
      } else if (is_any<StepShape_DimensionalSize, StepShape_DimensionalLocation, StepDimTol_GeometricTolerance, StepDimTol_Datum>(entity)) {
        dimensions_++;
      }
    }
    for (const auto& pd : products_)
      if (!used.contains(pd.get())) roots_.push_back(pd);
    for (const auto& placement : placements) place(placement);
  }

  // Custom attributes and materials attached to a product, and the notes of its drawing.
  void read_property(const occ::handle<StepRepr_PropertyDefinitionRepresentation>& link) {
    const auto definition = link->Definition().PropertyDefinition();
    if (definition.IsNull() || link->UsedRepresentation().IsNull()) return;
    auto product = definition->Definition().ProductDefinition();
    if (product.IsNull())
      if (auto shape = definition->Definition().ProductDefinitionShape(); !shape.IsNull())
        product = shape->Definition().ProductDefinition();
    const std::string name = text(definition->Name());
    if (name == "semantic text") { // the standard name for a note, which looks like an attribute otherwise
      if (const auto aspect = definition->Definition().ShapeAspect(); !aspect.IsNull() && !aspect->OfShape().IsNull())
        product = aspect->OfShape()->Definition().ProductDefinition();
      std::string note;
      for (int i = 1; i <= link->UsedRepresentation()->NbItems(); i++) // some programs write each line on its own, or "/n" between them
        if (const std::string line = item_value(link->UsedRepresentation()->ItemsValue(i)); line != "/n") note += (note.empty() ? "" : "\n") + line;
      texts_.push_back({product, "note", note});
      return;
    }
    if (product.IsNull()) return;
    if (name.find("validation property") != std::string::npos) { // checksums, not attributes
      for (int i = 1; i <= link->UsedRepresentation()->NbItems(); i++) {
        const auto item = link->UsedRepresentation()->ItemsValue(i);
        std::string value = item_value(item);
        if (const auto point = as<StepGeom_CartesianPoint>(item); !point.IsNull() && point->NbCoordinates() == 3)
          value = number(point->CoordinatesValue(1)) + ", " + number(point->CoordinatesValue(2)) + ", " + number(point->CoordinatesValue(3));
        texts_.push_back({product, name + ", " + text(item->Name()), value});
      }
      return;
    }
    const bool material = name.find("material") != std::string::npos;
    for (int i = 1; i <= link->UsedRepresentation()->NbItems(); i++) {
      const auto item = link->UsedRepresentation()->ItemsValue(i);
      const std::string value = item_value(item);
      if (value.empty()) continue;
      auto& details = details_[product.get()];
      const std::string label = text(item->Name());
      if (material && details.material.empty() && !as<StepRepr_DescriptiveRepresentationItem>(item).IsNull()) details.material = value; // its density is a number
      else details.properties.push_back({label.empty() ? name : label, value});
    }
  }

  static std::string number(double v) {
    char buffer[32];
    std::snprintf(buffer, sizeof buffer, "%.12g", v);
    return buffer;
  }

  static std::string item_value(const occ::handle<StepRepr_RepresentationItem>& item) {
    if (auto words = as<StepRepr_DescriptiveRepresentationItem>(item)) return text(words->Description());
    if (auto real = as<StepRepr_RealRepresentationItem>(item)) return number(real->Value());
    if (auto integer = as<StepRepr_IntegerRepresentationItem>(item)) return std::to_string(integer->Value());
    if (auto measure = as<StepRepr_MeasureRepresentationItem>(item))
      if (const auto amount = measure->Measure(); !amount.IsNull()) return number(amount->ValueComponent()) + unit_text(amount->UnitComponent());
    return "";
  }

  // Like " kg m^-3". Empty if one of its parts has no short name here.
  static std::string unit_text(const StepBasic_Unit& unit) {
    static constexpr const char* prefixes[] = {"E", "P", "T", "G", "M", "k", "h", "da", "d", "c", "m", "u", "n", "p", "f", "a"};
    static constexpr const char* names[] = {"m", "g", "s", "A", "K", "mol", "cd", "rad", "sr", "Hz", "N", "Pa", "J", "W", "C"}; // the others are electrical
    const auto name = [](const occ::handle<StepBasic_NamedUnit>& one) -> std::string {
      const auto si = as<StepBasic_SiUnit>(one);
      if (si.IsNull() || si->Name() >= std::size(names) || (si->HasPrefix() && si->Prefix() >= std::size(prefixes))) return "";
      return std::string(si->HasPrefix() ? prefixes[si->Prefix()] : "") + names[si->Name()];
    };
    std::string out;
    if (const auto derived = unit.DerivedUnit(); !derived.IsNull()) {
      for (int i = 1; i <= derived->NbElements(); i++) {
        const auto element = derived->ElementsValue(i);
        const std::string one = element.IsNull() ? "" : name(element->Unit());
        if (one.empty() || element->Exponent() == 0) return "";
        char power[32] = "";
        if (element->Exponent() != 1) std::snprintf(power, sizeof power, "^%g", element->Exponent());
        out += " " + one + power;
      }
    } else if (const std::string one = name(unit.NamedUnit()); !one.empty()) {
      out = " " + one;
    }
    return out;
  }

  void read_layers() {
    for (const auto& layer : layers_) {
      const std::string name = text(layer->Name());
      if (name.empty()) continue;
      for (int i = 1; i <= layer->NbAssignedItems(); i++) {
        auto item = layer->AssignedItemsValue(i).Value();
        if (auto styled = as<StepVisual_StyledItem>(item)) item = styled->ItemAP242().Value();
        if (const TopoDS_Shape shape = shape_of(item); !shape.IsNull()) layers_of_[shape.TShape().get()].push_back(name);
      }
    }
  }

  void read_header() {
    FileInfo& file = out_.file;
    const auto joined = [](int count, const auto& value) {
      std::string all;
      for (int i = 1; i <= count; i++)
        if (const std::string one = text(value(i)); !one.empty()) all += (all.empty() ? "" : ", ") + one;
      return all;
    };
    for (auto it = model_->Header(); it.More(); it.Next()) {
      if (auto name = as<HeaderSection_FileName>(it.Value())) {
        file.name = text(name->Name());
        file.date = text(name->TimeStamp());
        file.author = joined(name->NbAuthor(), [&](int i) { return name->AuthorValue(i); });
        file.organization = joined(name->NbOrganization(), [&](int i) { return name->OrganizationValue(i); });
        file.system = text(name->OriginatingSystem());
        file.preprocessor = text(name->PreprocessorVersion());
        if (const std::string by = text(name->Authorisation()); !by.empty()) file.stated.push_back({"", "authorization", by, {}});
      } else if (auto schema = as<HeaderSection_FileSchema>(it.Value())) {
        file.schema = joined(schema->NbSchemaIdentifiers(), [&](int i) { return schema->SchemaIdentifiersValue(i); });
      } else if (auto about = as<HeaderSection_FileDescription>(it.Value())) {
        file.description = joined(about->NbDescription(), [&](int i) { return about->DescriptionValue(i); });
      }
    }
    // The unit most shapes use, by its size in mm.
    std::unordered_map<std::string, int> votes;
    for (const auto& [product, representation] : representation_of_) {
      const double mm = units(representation).factors.LengthFactor();
      const auto is = [&](double size) { return std::abs(mm - size) < 1e-6 * size; };
      votes[is(1) ? "millimetre" : is(25.4) ? "inch" : is(1000) ? "metre" : is(10) ? "centimetre" : is(304.8) ? "foot"
            : is(0.001) ? "micrometre" : std::to_string(mm) + " mm"]++;
    }
    for (const auto& [unit, count] : votes)
      if (file.unit.empty() || count > votes[file.unit] || (count == votes[file.unit] && unit < file.unit)) file.unit = unit;
  }

  static std::string day(const occ::handle<StepBasic_Date>& date) {
    const auto calendar = as<StepBasic_CalendarDate>(date);
    if (calendar.IsNull() || calendar->YearComponent() <= 0) return ""; // some programs fill in the year 0
    char buffer[40];
    std::snprintf(buffer, sizeof buffer, "%04d-%02d-%02d", calendar->YearComponent(), calendar->MonthComponent(), calendar->DayComponent());
    return buffer;
  }

  static std::string moment(const occ::handle<StepBasic_DateAndTime>& when) {
    std::string out = when.IsNull() ? "" : day(when->DateComponent());
    if (out.empty() || when->TimeComponent().IsNull()) return out;
    const auto time = when->TimeComponent();
    char buffer[40];
    std::snprintf(buffer, sizeof buffer, " %02d:%02d", time->HourComponent(), time->HasMinuteComponent() ? time->MinuteComponent() : 0);
    return out + buffer;
  }

  static std::string listed(std::initializer_list<std::string> parts, const char* between = ", ") {
    std::string out;
    for (const std::string& part : parts)
      if (!part.empty()) out += (out.empty() ? "" : between) + part;
    return out;
  }

  static std::string who(const occ::handle<StepBasic_Person>& person, const occ::handle<StepBasic_Organization>& organization) {
    std::string name;
    if (!person.IsNull()) {
      name = listed({person->HasFirstName() ? text(person->FirstName()) : "", person->HasLastName() ? text(person->LastName()) : ""}, " ");
      if (name.empty()) name = text(person->Id());
    }
    return listed({name, organization.IsNull() ? "" : text(organization->Name())});
  }

  static std::string who(const occ::handle<StepBasic_PersonAndOrganization>& both) {
    return both.IsNull() ? "" : who(both->ThePerson(), both->TheOrganization());
  }

  // Like "creation date".
  template <class Role> static std::string role(const occ::handle<Role>& role, const char* otherwise) {
    std::string name;
    if constexpr (std::is_same_v<Role, StepBasic_ApprovalRole>) name = role.IsNull() ? "" : text(role->Role());
    else name = role.IsNull() ? "" : text(role->Name());
    std::replace(name.begin(), name.end(), '_', ' ');
    return name.empty() ? otherwise : name;
  }

  // What the file says in words about itself and its parts, besides the header and the attributes. Only what is filled in.
  void read_stated() {
    const Entity whole = roots_.size() == 1 ? roots_[0].get() : nullptr;
    const auto say = [&](const Product& about, const std::string& name, const std::string& value) {
      if (value.empty()) return;
      Stated one{"", name, value, {}};
      if (!about.IsNull() && about.get() != whole) {
        one.bodies = bodies_of_[about.get()];
        if (one.bodies.empty()) one.of = product_name(about);
      }
      out_.file.stated.push_back(std::move(one));
    };
    // About everything that an entity is assigned to.
    const auto assigned = [&](const occ::handle<Standard_Transient>& entity, const std::string& name, const std::string& value) {
      bool found = false;
      for (auto it = graph_.Shareds(entity); it.More(); it.Next())
        if (const auto owner = owner_.find(it.Value().get()); owner != owner_.end()) say(owner->second, name, value), found = true;
      if (!found) say({}, name, value);
    };

    for (const auto& product : products_) {
      if (const auto formation = product->Formation(); !formation.IsNull()) {
        say(product, "revision", text(formation->Id()));
        say(product, "revision description", text(formation->Description()));
      }
      if (const auto representation = representation_of_.find(product.get()); representation != representation_of_.end())
        if (const Units& u = units(representation->second); u.stated) {
          char buffer[32];
          std::snprintf(buffer, sizeof buffer, "%.6g mm", u.precision);
          say(product, "modeling accuracy", buffer);
        }
    }
    for (const auto& entity : words_) {
      if (const auto a = as<StepBasic_ApprovalAssignment>(entity)) {
        const auto approval = a->AssignedApproval();
        if (approval.IsNull()) continue;
        assigned(entity, "approval", approval->Status().IsNull() ? "" : text(approval->Status()->Name()));
        assigned(entity, "approval level", text(approval->Level()));
      } else if (const auto on = as<StepBasic_ApprovalDateTime>(entity)) {
        const auto both = on->DateTime().DateAndTime();
        say({}, "approval date", both.IsNull() ? day(on->DateTime().Date()) : moment(both));
      } else if (const auto by = as<StepBasic_ApprovalPersonOrganization>(entity)) {
        const auto someone = by->PersonOrganization();
        const auto both = someone.PersonAndOrganization();
        say({}, role(by->Role(), "approver"), both.IsNull() ? who(someone.Person(), someone.Organization()) : who(both));
      } else if (const auto s = as<StepBasic_SecurityClassificationAssignment>(entity)) {
        const auto security = s->AssignedSecurityClassification();
        if (security.IsNull()) continue;
        assigned(entity, "security classification", security->SecurityLevel().IsNull() ? "" : text(security->SecurityLevel()->Name()));
        assigned(entity, "security classification name", text(security->Name()));
        assigned(entity, "security classification purpose", text(security->Purpose()));
      } else if (const auto d = as<StepBasic_DateAndTimeAssignment>(entity)) {
        assigned(entity, role(d->Role(), "date"), moment(d->AssignedDateAndTime()));
      } else if (const auto o = as<StepBasic_DateAssignment>(entity)) {
        assigned(entity, role(o->Role(), "date"), day(o->AssignedDate()));
      } else if (const auto p = as<StepBasic_PersonAndOrganizationAssignment>(entity)) {
        assigned(entity, role(p->Role(), "person"), who(p->AssignedPersonAndOrganization()));
      } else if (const auto g = as<StepBasic_OrganizationAssignment>(entity)) {
        assigned(entity, role(g->Role(), "organization"), who({}, g->AssignedOrganization()));
      } else if (const auto document = as<StepBasic_Document>(entity)) {
        const std::string name = text(document->Name()), more = document->HasDescription() ? text(document->Description()) : "";
        say({}, "document", listed({text(document->Id()), name, more == name ? "" : more}));
      } else if (const auto version = as<StepBasic_ProductDefinitionFormation>(entity)) {
        if (!owner_.contains(entity.get())) say({}, "document", text(version->Id())); // of nothing that is in the file: a standard
      } else if (const auto category = as<StepBasic_ProductRelatedProductCategory>(entity)) {
        for (int i = 1; i <= category->NbProducts(); i++)
          if (const auto owner = owner_.find(category->ProductsValue(i).get()); owner != owner_.end()) say(owner->second, "category", text(category->Name()));
      } else if (const auto view = as<StepVisual_CameraModel>(entity)) {
        say({}, "saved view", text(view->Name()));
      }
    }
    for (const auto& [product, name, value] : texts_) say(product, name, value);
    if (dimensions_) say({}, "dimensions, tolerances and datums", std::to_string(dimensions_) + ", which are not read");
  }

  Placed* find_use(const occ::handle<StepRepr_ProductDefinitionShape>& shape) {
    if (shape.IsNull()) return nullptr;
    auto found = use_.find(shape->Definition().ProductDefinitionRelationship().get());
    return found == use_.end() ? nullptr : &children_[found->second.first][found->second.second];
  }

  void place(const occ::handle<StepShape_ContextDependentShapeRepresentation>& placement) {
    Placed* use = find_use(placement->RepresentedProductRelation());
    auto relation = as<StepRepr_ShapeRepresentationRelationshipWithTransformation>(
      placement->RepresentationRelation());
    if (!use || relation.IsNull() || relation->Rep1().IsNull() || relation->Rep2().IsNull()) return;
    use->placed = transform(relation, use->transform);
    // Some exporters write the relationship from parent to child.
    auto from = product_of_.find(relation->Rep1().get()), to = product_of_.find(relation->Rep2().get());
    if (to != product_of_.end() && to->second == use->child.get() &&
        (from == product_of_.end() || from->second != use->child.get()))
      use->transform.Invert();
  }

  const std::unordered_set<Entity>& items_of(const occ::handle<StepRepr_Representation>& rep) {
    auto [entry, added] = items_.try_emplace(rep.get());
    if (added)
      for (int i = 1; i <= rep->NbItems(); i++) entry->second.insert(rep->ItemsValue(i).get());
    return entry->second;
  }

  // The standard: a point goes to origin + scale * axes * point, and the axes may mirror. OCCT goes to (origin + axes * point) / scale
  // and never mirrors, for placements and for repeats inside a part. So give it the numbers that lead it to the right place.
  static void correct(const occ::handle<StepGeom_CartesianTransformationOperator3d>& op) {
    const auto origin = op->LocalOrigin();
    if (origin.IsNull() || origin->NbCoordinates() != 3) return;
    // An axis that is left out, or has no direction, is 0 here.
    const auto given = [](const occ::handle<StepGeom_Direction>& axis) {
      return axis.IsNull() || axis->NbDirectionRatios() != 3 ? gp_XYZ() : gp_XYZ(axis->DirectionRatiosValue(1), axis->DirectionRatiosValue(2), axis->DirectionRatiosValue(3));
    };
    const auto is = [](const gp_XYZ& axis) { return axis.Modulus() > 0; };
    // The part of an axis that is square to two others, with a length of 1.
    const auto square = [](gp_XYZ v, const gp_XYZ& a, const gp_XYZ& b) {
      v /= v.Modulus();
      v -= a * v.Dot(a);
      v -= b * v.Dot(b);
      return v.Modulus() > 1e-9 ? v / v.Modulus() : gp_XYZ();
    };
    const auto direction = [](const gp_XYZ& v) {
      occ::handle<StepGeom_Direction> made = new StepGeom_Direction;
      made->Init3D(new TCollection_HAsciiString(""), v.X(), v.Y(), v.Z());
      return made;
    };
    // What the standard takes for an axis that is left out. So a file can mirror without giving all three, while OCCT works out the
    // missing ones from the others and turns the part. If y is given and lies along the other two, only OCCT's way makes sense.
    const gp_XYZ first = given(op->Axis1()), second = given(op->Axis2()), third = given(op->Axis3());
    const gp_XYZ z = square(is(third) ? third : gp_XYZ(0, 0, 1), {}, {});
    gp_XYZ x = square(is(first) ? first : gp_XYZ(1, 0, 0), z, {});
    if (!is(x) && !is(first)) x = {0, 1, 0};
    const gp_XYZ y = square(is(second) ? second : gp_XYZ(0, 1, 0), z, x);
    const bool mirrors = x.Crossed(y).Dot(z) < 0, sense = is(x) && (is(y) || is(third) || !is(second));
    if (sense && (mirrors || !is(first) || !is(third))) op->SetAxis1(direction(mirrors ? x * -1 : x)), op->SetAxis3(direction(mirrors ? z * -1 : z));
    const double scale = (op->HasScale() ? op->Scale() : 1) * (mirrors ? -1 : 1);
    if (scale == 1 || std::abs(scale) < 1e-100) return;
    occ::handle<StepGeom_CartesianPoint> moved = new StepGeom_CartesianPoint;
    moved->Init3D(origin->Name(), origin->CoordinatesValue(1) / scale, origin->CoordinatesValue(2) / scale, origin->CoordinatesValue(3) / scale);
    op->SetLocalOrigin(moved);
    op->SetScale(1 / scale);
  }

  // Returns whether the file says it clearly.
  bool transform(const occ::handle<StepRepr_ShapeRepresentationRelationshipWithTransformation>& relation, gp_Trsf& result) {
    auto op = relation->TransformationOperator();
    if (auto cartesian = as<StepGeom_CartesianTransformationOperator3d>(op.Value())) {
      return StepToGeom::MakeTransformation3d(cartesian, result, units(relation->Rep2()).factors);
    }
    auto item = op.ItemDefinedTransformation();
    if (item.IsNull()) return false;
    auto from = as<StepGeom_Axis2Placement3d>(item->TransformItem1());
    auto to = as<StepGeom_Axis2Placement3d>(item->TransformItem2());
    if (from.IsNull() || to.IsNull()) return false;
    // Some exporters write the two placements the wrong way round.
    const auto &first = items_of(relation->Rep1()), &second = items_of(relation->Rep2());
    if (!(first.contains(from.get()) && second.contains(to.get())) &&
        first.contains(to.get()) && second.contains(from.get()))
      std::swap(from, to);
    auto a = StepToGeom::MakeAxis2Placement(from, units(relation->Rep1()).factors);
    auto b = StepToGeom::MakeAxis2Placement(to, units(relation->Rep2()).factors);
    if (a.IsNull() || b.IsNull()) return false;
    result.SetTransformation(gp_Ax3(b->Ax2()), gp_Ax3(a->Ax2()));
    return true;
  }

  const Units& units(const occ::handle<StepRepr_Representation>& rep) {
    occ::handle<StepRepr_RepresentationContext> context;
    if (!rep.IsNull()) context = rep->ContextOfItems();
    auto [entry, added] = units_.try_emplace(context.get());
    Units& result = entry->second;
    if (!added) return result;
    result.factors.SetCascadeUnit(1.0); // millimetres
    occ::handle<StepRepr_GlobalUnitAssignedContext> assigned;
    occ::handle<StepRepr_GlobalUncertaintyAssignedContext> uncertainty;
    if (auto c = as<StepGeom_GeomRepContextAndGlobUnitAssCtxAndGlobUncertaintyAssCtx>(context)) {
      assigned = c->GlobalUnitAssignedContext();
      uncertainty = c->GlobalUncertaintyAssignedContext();
    } else if (auto g = as<StepGeom_GeometricRepresentationContextAndGlobalUnitAssignedContext>(context)) {
      assigned = g->GlobalUnitAssignedContext();
    }
    STEPConstruct_UnitContext unit;
    if (!assigned.IsNull()) {
      unit.ComputeFactors(assigned, result.factors);
      result.factors.InitializeFactors(unit.LengthFactor(), unit.PlaneAngleFactor(), unit.SolidAngleFactor());
    }
    if (!uncertainty.IsNull()) unit.ComputeTolerance(uncertainty);
    if (unit.HasUncertainty()) result.precision = unit.Uncertainty() * unit.LengthFactor(), result.stated = true;
    return result;
  }

  // Each product on its own: the assembly above already knows where everything goes.
  void transfer_shapes() {
    auto& parameters = model_->InternalParameters;
    parameters.ReadAssemblyLevel = DESTEP_Parameters::ReadMode_AssemblyLevel_Shape;
    parameters.ReadTessellated = DESTEP_Parameters::RWMode_Tessellated_OnNoBRep; // else those bodies come twice
    std::unordered_set<Entity> roots;
    for (const auto& root : roots_) roots.insert(root.get());
    for (const auto& pd : products_) {
      parameters.ReadRootTransformation = roots.contains(pd.get());
      reader_.TransferEntity(pd);
    }
  }

  TopoDS_Shape shape_of(const occ::handle<Standard_Transient>& entity) const {
    auto binder = entity.IsNull() ? occ::handle<Transfer_Binder>() : transfer_->Find(entity);
    return binder.IsNull() ? TopoDS_Shape() : TransferBRep::ShapeResult(binder);
  }

  void read_styles() {
    STEPConstruct_Styles styles(reader_.WS());
    if (!styles.LoadStyles()) return;
    // Root styles first: they can be overridden by the leaf ones.
    for (int i = 1; i <= styles.NbRootStyles(); i++)
      if (!overridden(styles.RootStyle(i), true)) apply_style(styles, styles.RootStyle(i), 0);
    for (int i = 1; i <= styles.NbStyles(); i++)
      if (!overridden(styles.Style(i), false)) apply_style(styles, styles.Style(i), 0);
  }

  bool overridden(const occ::handle<StepVisual_StyledItem>& style, bool root) const {
    for (auto it = graph_.Sharings(style); it.More(); it.Next()) {
      auto other = as<StepVisual_OverRidingStyledItem>(it.Value());
      if (!other.IsNull() && (!root || !as<StepShape_ShapeRepresentation>(other->ItemAP242().Value()).IsNull()))
        return true;
    }
    return false;
  }

  void apply_style(const STEPConstruct_Styles& styles, const occ::handle<StepVisual_StyledItem>& style, int depth) {
    if (style.IsNull() || depth > max_depth) return;
    if (auto overriding = as<StepVisual_OverRidingStyledItem>(style))
      apply_style(styles, overriding->OverRiddenStyle(), depth + 1);

    occ::handle<StepVisual_Colour> surface, boundary, curve;
    STEPConstruct_RenderingProperties rendering;
    bool component = false;
    styles.GetColors(style, surface, boundary, curve, rendering, component);
    std::optional<Color> color;
    double r, g, b;
    if (rendering.IsDefined()) {
      const auto rgba = rendering.GetRGBAColor();
      rgba.GetRGB().Values(r, g, b, Quantity_TOC_sRGB);
      color = {float(r), float(g), float(b), rgba.Alpha()};
    } else if (Quantity_Color rgb; !surface.IsNull() && STEPConstruct_Styles::DecodeColor(surface, rgb)) {
      rgb.Values(r, g, b, Quantity_TOC_sRGB);
      color = {float(r), float(g), float(b), 1.f};
    }

    bool one_copy = false;
    if (Placed* use = styled_use(style, one_copy)) {
      if (color) use->color = color;
      return;
    }
    const TopoDS_Shape shape = shape_of(style->ItemAP242().Value());
    if (shape.IsNull()) return;
    if (color) color_of_[shape.TShape().get()] = *color;
  }

  // The instance a style applies to, if it is for one placement rather than for the part.
  // `one_copy` also says so if it is one deep inside of an assembly, which is not found.
  Placed* styled_use(const occ::handle<StepVisual_StyledItem>& style, bool& one_copy) {
    for (int i = 1; i <= style->NbStyles(); i++) {
      auto by_context = as<StepVisual_PresentationStyleByContext>(style->StylesValue(i));
      if (by_context.IsNull()) continue;
      auto context = by_context->StyleContext().Representation();
      if (context.IsNull()) continue;
      for (auto it = graph_.Sharings(context); it.More(); it.Next())
        if (auto sdr = as<StepShape_ShapeDefinitionRepresentation>(it.Value())) {
          const auto shape = as<StepRepr_ProductDefinitionShape>(sdr->Definition().PropertyDefinition());
          if (Placed* use = find_use(shape)) return use;
          one_copy = one_copy || (!shape.IsNull() && !shape->Definition().ProductDefinitionRelationship().IsNull());
        }
    }
    return nullptr;
  }

  // What the file hides: styled items, and all that is on a hidden layer and on none that shows, as OCCT's own viewer does it.
  void read_hidden() {
    if (invisible_.empty()) return;
    std::unordered_set<const void*> shown, listed;
    for (const auto& item : invisible_) listed.insert(item.get());
    const auto each = [&](bool hidden, const auto& work) {
      for (const auto& layer : layers_)
        for (int i = 1; i <= layer->NbAssignedItems() && listed.contains(layer.get()) == hidden; i++) {
          const auto [use, item] = meant_by(layer->AssignedItemsValue(i).Value());
          if (use || !item.IsNull()) work(use, item, use ? static_cast<const void*>(use) : item.get());
        }
    };
    each(false, [&](Placed*, const auto&, const void* thing) { shown.insert(thing); });
    each(true, [&](Placed* use, const auto& item, const void* thing) { if (!shown.contains(thing)) hide(use, item); });
    for (const auto& style : invisible_)
      if (!as<StepVisual_StyledItem>(style).IsNull()) {
        const auto [use, item] = meant_by(style);
        hide(use, item);
      }
  }

  // One placement of a part, or the shape. Neither if it is a placement that is not found: better shown than all copies hidden.
  std::pair<Placed*, occ::handle<Standard_Transient>> meant_by(const occ::handle<Standard_Transient>& item) {
    const auto style = as<StepVisual_StyledItem>(item);
    if (style.IsNull()) return {nullptr, item};
    bool one_copy = !as<StepVisual_ContextDependentOverRidingStyledItem>(item).IsNull();
    if (Placed* use = styled_use(style, one_copy)) return {use, {}};
    return {nullptr, one_copy ? occ::handle<Standard_Transient>() : style->ItemAP242().Value()};
  }

  void hide(Placed* use, const occ::handle<Standard_Transient>& item) {
    if (use) use->hidden = true;
    const TopoDS_Shape shape = shape_of(item);
    if (const auto whole = as<StepRepr_Representation>(item); !whole.IsNull()) {
      hidden_.insert(whole.get());
      for (const TopoDS_Shape& body : bodies_in(shape)) hidden_copies_[product_with(whole)].insert(body);
    } else if (!as<StepRepr_MappedItem>(item).IsNull()) { // shares its shape with the other copies
      for (auto it = graph_.Sharings(item); it.More(); it.Next())
        if (const auto parent = as<StepRepr_Representation>(it.Value()); !parent.IsNull()) {
          // OCCT moves the whole shape of a root to the root's own place, but not the single one that it keeps for this item.
          const TopoDS_Shape all = shape_of(parent), copy = all.TShape() == shape.TShape() ? all : shape.Moved(all.Location());
          for (const TopoDS_Shape& body : bodies_in(copy)) hidden_copies_[product_with(parent)].insert(body);
        }
    } else if (!shape.IsNull()) {
      hidden_.insert(shape.TShape().get());
      if (shape.ShapeType() < TopAbs_FACE)
        for (const TopoDS_Shape& body : bodies_in(shape)) hidden_.insert(body.TShape().get());
    }
  }

  // The part that a representation belongs to, also if it is only linked to the part's own one.
  Entity product_with(const occ::handle<StepRepr_Representation>& representation) const {
    const auto product = [&](const occ::handle<StepRepr_Representation>& one) {
      const auto found = product_of_.find(one.get());
      return found == product_of_.end() ? nullptr : found->second;
    };
    if (const Entity own = product(representation)) return own;
    for (auto it = graph_.Sharings(representation); it.More(); it.Next())
      if (const auto link = as<StepRepr_ShapeRepresentationRelationship>(it.Value());
          !link.IsNull() && as<StepRepr_ShapeRepresentationRelationshipWithTransformation>(link).IsNull())
        for (const auto& side : {link->Rep1(), link->Rep2()})
          if (const Entity other = product(side)) return other;
    return nullptr;
  }

  bool hidden_copy(const Product& product, const TopoDS_Shape& body) const {
    const auto copies = hidden_copies_.find(product.get());
    return copies != hidden_copies_.end() && copies->second.contains(body);
  }

  static std::string product_name(const Product& pd) {
    if (pd->Formation().IsNull() || pd->Formation()->OfProduct().IsNull()) return "";
    auto product = pd->Formation()->OfProduct();
    std::string name = text(product->Name());
    return name.empty() ? text(product->Id()) : name;
  }

  int add_node(Node node) {
    if (out_.nodes.size() >= max_nodes) throw std::runtime_error("the assembly has more than 1,000,000 parts");
    out_.nodes.push_back(std::move(node));
    return int(out_.nodes.size()) - 1;
  }

  void walk(const Placed& use, int parent, const TopLoc_Location& above, std::optional<Color> inherited, bool hidden, int depth) {
    if (depth > max_depth) throw std::runtime_error("the assembly is nested too deeply or contains itself");
    TopLoc_Location world = above;
    if (use.transform.Form() != gp_Identity) world = above * TopLoc_Location(use.transform);
    const std::string part = product_name(use.child);
    const std::string& name = use.name.empty() ? part : use.name;
    const auto children = children_.find(use.child.get());
    const TopoDS_Shape shape = shape_of(use.child);
    const bool assembly = children != children_.end() && !children->second.empty();

    if (!shape.IsNull())
      if (auto own = color_of_.find(shape.TShape().get()); own != color_of_.end() && assembly) inherited = own->second;
    if (use.color) inherited = use.color;
    hidden = hidden || use.hidden;

    std::vector<TopoDS_Shape> own = bodies_in(shape);
    if (!assembly) {
      if (own.empty()) out_.missing_parts++;
      add_bodies(own, shape, name, part, use, parent, world, inherited, hidden);
      return;
    }
    if (const auto whole = representation_of_.find(use.child.get()); whole != representation_of_.end()) hidden = hidden || hidden_.contains(whole->second.get());
    const int node = add_node({name, parent, -1, world, {}, false});
    const bool has_shape = !own.empty();
    for (Placed child : children->second) {
      if (!child.placed && !find_place(child, own, use.child)) {
        out_.unplaced_parts++;
        if (has_shape) continue; // most likely in there already, in the right place
      }
      walk(child, node, world, inherited, hidden, depth + 1);
    }
    add_bodies(own, shape, name, part, use, node, world, inherited, hidden);
  }

  // Some files give no place for a part, and instead repeat its shape inside the shape of the assembly.
  bool find_place(Placed& child, std::vector<TopoDS_Shape>& own, const Product& parent) {
    const std::vector<TopoDS_Shape> parts = bodies_in(shape_of(child.child));
    if (parts.empty()) return false;
    for (const TopoDS_Shape& first : own) {
      if (first.TShape() != parts[0].TShape()) continue;
      const TopLoc_Location place = first.Location() * parts[0].Location().Inverted();
      // The other bodies of the part must be there too. If not, this copy belongs to something else.
      std::vector<size_t> copies;
      for (const TopoDS_Shape& part : parts) {
        const gp_Trsf wanted = (place * part.Location()).Transformation();
        size_t i = 0;
        while (i < own.size() && !(own[i].TShape() == part.TShape() && same_place(own[i].Location().Transformation(), wanted) &&
                                   std::find(copies.begin(), copies.end(), i) == copies.end()))
          i++;
        if (i == own.size()) break;
        copies.push_back(i);
      }
      if (copies.size() < parts.size()) continue;
      child.transform = place.Transformation();
      child.hidden = child.hidden || std::all_of(copies.begin(), copies.end(), [&](size_t i) { return hidden_copy(parent, own[i]); });
      std::sort(copies.rbegin(), copies.rend());
      for (const size_t i : copies) own.erase(own.begin() + i);
      return true;
    }
    return false;
  }

  static bool same_place(const gp_Trsf& a, const gp_Trsf& b) {
    for (int row = 1; row <= 3; row++)
      for (int column = 1; column <= 4; column++)
        if (std::abs(a.Value(row, column) - b.Value(row, column)) > 1e-6) return false;
    return true;
  }

  std::vector<TopoDS_Shape> bodies_in(const TopoDS_Shape& shape) {
    std::vector<TopoDS_Shape> found;
    if (shape.IsNull()) return found;
    for (TopExp_Explorer it(shape, TopAbs_SOLID); it.More(); it.Next()) found.push_back(it.Current());
    for (TopExp_Explorer it(shape, TopAbs_SHELL, TopAbs_SOLID); it.More(); it.Next()) found.push_back(it.Current());
    if (TopExp_Explorer it(shape, TopAbs_FACE, TopAbs_SHELL); it.More()) {
      auto& loose = loose_faces_[shape.TShape().get()]; // one body, shared by repeats of this part
      if (loose.IsNull()) {
        TopoDS_Compound faces;
        BRep_Builder().MakeCompound(faces);
        for (; it.More(); it.Next()) BRep_Builder().Add(faces, it.Current().Located(shape.Location().Inverted() * it.Current().Location()));
        loose = faces;
      }
      found.push_back(loose.Located(shape.Location()));
    }
    return found;
  }

  // `found` are the bodies in `shape`.
  void add_bodies(const std::vector<TopoDS_Shape>& found, const TopoDS_Shape& shape, const std::string& name, const std::string& part,
                  const Placed& use, int parent, const TopLoc_Location& world, const std::optional<Color>& inherited, bool hidden) {
    if (found.empty()) return;
    if (found.size() > 1) parent = add_node({name, parent, -1, world, {}, false});
    std::optional<Color> part_color;
    if (auto own = color_of_.find(shape.TShape().get()); own != color_of_.end()) part_color = own->second;

    const double precision = precision_of(use.child);
    for (size_t i = 0; i < found.size(); i++) {
      const TopoDS_TShape* key = found[i].TShape().get();
      auto [entry, added] = body_of_.try_emplace(key, int(out_.bodies.size()));
      if (added) {
        out_.bodies.push_back(make_body(found[i], part, part_color, precision));
        bodies_of_[use.child.get()].push_back(entry->second);
        describe(out_.bodies.back(), use.child, shape, found[i]);
      }
      const Body& body = out_.bodies[entry->second];
      Node node{found.size() > 1 ? name + " " + std::to_string(i + 1) : name, parent, entry->second,
                world * found[i].Location(), {}, hidden || hidden_.contains(key) || hidden_.contains(shape.TShape().get()) || hidden_copy(use.child, found[i])};
      if (use.color || !body.color) node.color = inherited;
      add_node(std::move(node));
    }
  }

  // OCCT also leaves out what it cannot read of a boundary, which fills in the hole or opens the outline.
  bool misses_boundary(const occ::handle<StepShape_FaceSurface>& face) const {
    for (int i = 1; !face.IsNull() && i <= face->NbBounds(); i++) {
      const auto bound = face->BoundsValue(i);
      const auto loop = bound.IsNull() ? occ::handle<StepShape_EdgeLoop>() : as<StepShape_EdgeLoop>(bound->Bound());
      if (loop.IsNull()) continue;
      int edges = 0;
      for (TopExp_Explorer edge(shape_of(loop), TopAbs_EDGE); edge.More(); edge.Next()) edges++;
      if (edges < loop->NbEdgeList()) return true;
    }
    return false;
  }

  bool gave_up_on(const occ::handle<Standard_Transient>& entity) const {
    return (!as<StepShape_ManifoldSolidBrep>(entity).IsNull() || !as<StepVisual_TessellatedSolid>(entity).IsNull() ||
            !as<StepVisual_TessellatedShell>(entity).IsNull()) && shape_of(entity).IsNull();
  }

  // Ready-made triangles can come with an exact shape. Then only that is read.
  bool has_exact_version(const occ::handle<Standard_Transient>& entity) const {
    if (const auto face = as<StepVisual_TessellatedFace>(entity); !face.IsNull() && face->HasGeometricLink())
      return !shape_of(face->GeometricLink().Face()).IsNull();
    if (const auto shell = as<StepVisual_TessellatedShell>(entity); !shell.IsNull() && shell->HasTopologicalLink())
      return !shape_of(shell->TopologicalLink()).IsNull();
    if (const auto solid = as<StepVisual_TessellatedSolid>(entity); !solid.IsNull() && solid->HasGeometricLink())
      return !shape_of(solid->GeometricLink()).IsNull();
    return false;
  }

  // How many faces a shell lists that are not in the file, or are of a type that nobody knows.
  static int missing_faces(const occ::handle<Standard_Transient>& entity) {
    if (!is_exactly<StepShape_ClosedShell, StepShape_OpenShell, StepShape_ConnectedFaceSet>(entity)) return 0; // an oriented shell only repeats them
    const auto shell = as<StepShape_ConnectedFaceSet>(entity);
    int missing = 0;
    for (int i = 1; i <= shell->NbCfsFaces(); i++) {
      const auto face = shell->CfsFacesValue(i);
      const auto turned = as<StepShape_OrientedFace>(face);
      missing += face.IsNull() || (!turned.IsNull() && turned->FaceElement().IsNull());
    }
    return missing;
  }

  // OCCT leaves out a face or a whole solid that it cannot read, and carries on. Find the body it belongs to.
  void count_lost_faces() {
    bool gave_up = false;
    std::vector<std::pair<occ::handle<Standard_Transient>, int>> incomplete;
    std::unordered_set<const TopoDS_TShape*> bad;
    for (int i = 1; i <= model_->NbEntities(); i++) {
      gave_up = gave_up || gave_up_on(model_->Value(i));
      if (const int missing = missing_faces(model_->Value(i))) incomplete.push_back({model_->Value(i), missing});
      if (const auto face = as<StepShape_FaceSurface>(model_->Value(i)); misses_boundary(face))
        if (const TopoDS_Shape shape = shape_of(face); !shape.IsNull()) bad.insert(shape.TShape().get());
    }
    for (Body& body : out_.bodies)
      for (TopExp_Explorer face(body.shape, TopAbs_FACE); !bad.empty() && face.More(); face.Next())
        if (bad.contains(face.Current().TShape().get())) body.bad_faces.insert(face.Current().TShape().get());

    // `count` faces that `start` is or lists. If it was read, they are only lost with a solid that was not.
    const auto lose = [&](const occ::handle<Standard_Transient>& start, int count, bool read) {
      std::vector<occ::handle<Standard_Transient>> above{start};
      std::unordered_set<Entity> seen;
      int* lost = nullptr;
      for (size_t next = 0; next < above.size() && lost != &out_.lost_faces; next++)
        for (auto it = graph_.Sharings(above[next]); it.More(); it.Next()) {
          if (!as<StepShape_ShapeRepresentation>(it.Value()).IsNull()) lost = &out_.lost_faces; // so it is meant to be seen
          else if (seen.insert(it.Value().get()).second && !as<StepRepr_RepresentationItem>(it.Value()).IsNull()) above.push_back(it.Value());
        }
      if (!lost || std::any_of(above.begin(), above.end(), [&](const auto& entity) { return has_exact_version(entity); })) return;
      if (read && std::none_of(above.begin(), above.end(), [&](const auto& entity) { return gave_up_on(entity); })) return;
      for (const auto& entity : above)
        if (const auto body = body_of_.find(shape_of(entity).TShape().get()); body != body_of_.end()) lost = &out_.bodies[body->second].lost_faces;
      *lost += count;
    };
    for (const auto& [shell, missing] : incomplete) lose(shell, missing, false);
    for (int i = 1; i <= model_->NbEntities(); i++) {
      const occ::handle<Standard_Transient> face = model_->Value(i);
      if (as<StepVisual_TessellatedFace>(face).IsNull() && (as<StepShape_Face>(face).IsNull() || !as<StepShape_OrientedFace>(face).IsNull())) continue;
      const bool read = !shape_of(face).IsNull();
      if (gave_up || !read) lose(face, 1, read);
    }
  }

  void describe(Body& body, const Product& pd, const TopoDS_Shape& part, const TopoDS_Shape& solid) {
    for (const TopoDS_Shape& shape : {part, solid})
      if (const auto layers = layers_of_.find(shape.TShape().get()); layers != layers_of_.end())
        for (const std::string& layer : layers->second)
          if (std::find(body.layers.begin(), body.layers.end(), layer) == body.layers.end()) body.layers.push_back(layer);
    if (pd.IsNull()) return;
    if (const auto details = details_.find(pd.get()); details != details_.end()) {
      body.material = details->second.material;
      body.properties = details->second.properties;
    }
    if (pd->Formation().IsNull() || pd->Formation()->OfProduct().IsNull()) return;
    body.part_id = text(pd->Formation()->OfProduct()->Id());
    body.description = text(pd->Formation()->OfProduct()->Description());
  }

  double precision_of(const Product& pd) {
    auto rep = pd.IsNull() ? representation_of_.end() : representation_of_.find(pd.get());
    return rep == representation_of_.end() ? 1e-4 : units(rep->second).precision;
  }

  Body make_body(const TopoDS_Shape& shape, const std::string& name, std::optional<Color> color, double precision) {
    Body body{shape.Located(TopLoc_Location()), name, color, {}, precision};
    auto find = [&](const TopoDS_Shape& s) -> std::optional<Color> {
      auto it = color_of_.find(s.TShape().get());
      return it == color_of_.end() ? std::nullopt : std::optional(it->second);
    };
    if (auto own = find(shape)) body.color = own;
    auto face_color = [&](const TopoDS_Shape& face, const std::optional<Color>& shell) {
      auto own = find(face);
      if (own || shell) body.face_colors[face.TShape().get()] = own ? *own : *shell;
    };
    for (TopExp_Explorer shell(body.shape, TopAbs_SHELL); shell.More(); shell.Next())
      for (TopExp_Explorer face(shell.Current(), TopAbs_FACE); face.More(); face.Next())
        face_color(face.Current(), find(shell.Current()));
    for (TopExp_Explorer face(body.shape, TopAbs_FACE, TopAbs_SHELL); face.More(); face.Next())
      face_color(face.Current(), {});
    return body;
  }

  void loose_shapes() {
    out_.nodes.clear();
    out_.missing_parts = out_.unplaced_parts = 0;
    model_->InternalParameters.ReadAssemblyLevel = DESTEP_Parameters::ReadMode_AssemblyLevel_All;
    model_->InternalParameters.ReadAllShapes = true;
    reader_.ClearShapes();
    reader_.TransferRoots();
    for (int i = 1; i <= reader_.NbShapes(); i++)
      add_bodies(bodies_in(reader_.Shape(i)), reader_.Shape(i), "", "", {}, -1, {}, {}, false);
  }

  STEPControl_Reader& reader_;
  occ::handle<StepData_StepModel> model_;
  const Interface_Graph& graph_;
  occ::handle<Transfer_TransientProcess> transfer_;
  Model out_;

  struct Details {
    std::string material;
    std::vector<std::pair<std::string, std::string>> properties;
  };
  std::unordered_map<Entity, Details> details_;
  std::vector<occ::handle<Standard_Transient>> words_; // for read_stated
  std::vector<std::tuple<Product, std::string, std::string>> texts_; // checksums and notes
  size_t dimensions_ = 0;
  std::unordered_map<Entity, Product> owner_; // of a product and its version
  std::unordered_map<Entity, std::vector<int>> bodies_of_;
  std::vector<occ::handle<StepVisual_PresentationLayerAssignment>> layers_;
  std::unordered_map<const TopoDS_TShape*, std::vector<std::string>> layers_of_;
  std::vector<Product> products_, roots_;
  std::unordered_map<Entity, std::vector<Placed>> children_;
  std::unordered_map<Entity, std::pair<Entity, size_t>> use_;
  std::unordered_map<Entity, Entity> product_of_;
  std::unordered_map<Entity, occ::handle<StepRepr_Representation>> representation_of_;
  std::unordered_map<Entity, std::unordered_set<Entity>> items_;
  std::unordered_map<Entity, Units> units_;
  std::unordered_map<const TopoDS_TShape*, Color> color_of_;
  std::vector<occ::handle<Standard_Transient>> invisible_; // styled items and layers
  std::unordered_set<const void*> hidden_; // shapes wherever they are, and whole representations
  std::unordered_map<Entity, std::unordered_set<TopoDS_Shape, TopTools_ShapeMapHasher, TopTools_ShapeMapHasher>> hidden_copies_; // in one product
  std::unordered_map<const TopoDS_TShape*, int> body_of_;
  std::unordered_map<const TopoDS_TShape*, TopoDS_Shape> loose_faces_;
};

} // namespace

Model read_step(const std::filesystem::path& path) {
  auto start = Clock::now();
  std::ifstream file(path, std::ios::binary);
  if (!file) throw std::runtime_error("cannot open the file");
  char head[256] = {};
  file.read(head, sizeof head);
  if (std::string_view(head, size_t(file.gcount())).find("ISO-10303-21") == std::string_view::npos)
    throw std::runtime_error("this is not a STEP file");
  file.clear();
  file.seekg(0);

  STEPControl_Reader reader;
  if (reader.ReadStream("model.step", file) != IFSelect_RetDone || reader.StepModel().IsNull())
    throw std::runtime_error("the STEP file is damaged or incomplete");
  const double parse_ms = ms_since(start);

  start = Clock::now();
  // Repair is ours to schedule, per body. OCCT ignores this call if it comes before ReadStream.
  reader.SetShapeProcessFlags(ShapeProcess::OperationsFlags());
  Model model = Importer(reader).run();
  model.parse_ms = parse_ms;
  model.build_ms = ms_since(start);
  if (model.bodies.empty()) throw std::runtime_error("the STEP file has no solids or surfaces to show");
  return model;
}
