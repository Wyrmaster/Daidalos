// STEP file reading and writing (units: millimetres), and the shape list used to hand several shapes across.
#include "daidalos-kernel/src/internal.h"

#include <BRepCheck_Analyzer.hxx>
#include <IFSelect_ReturnStatus.hxx>
#include <Interface_Static.hxx>
#include <Message.hxx>
#include <Message_Messenger.hxx>
#include <Message_PrinterOStream.hxx>
#include <STEPControl_Reader.hxx>
#include <STEPControl_Writer.hxx>
#include <TopExp_Explorer.hxx>

#include "daidalos-kernel/src/bridge.rs.h"

namespace daidalos {

namespace {

// Largest number of solids read from, or written to, one file.
constexpr std::size_t kMaxStepShapes = 10000;

// OCCT prints progress and warnings of the STEP translators to stdout; the kernel reports problems as errors only.
void silence_messages() {
  static const bool done = [] {
    Message::DefaultMessenger()->RemovePrinters(STANDARD_TYPE(Message_PrinterOStream));
    return true;
  }();
  (void)done;
}

void require_unit(const char *parameter) {
  if (!Interface_Static::SetCVal(parameter, "MM")) {
    throw std::runtime_error(std::string("OpenCascade does not accept millimetres for ") + parameter);
  }
}

void require_valid_solids(const OcctShapeList &solids) {
  std::size_t number = 1;
  for (const TopoDS_Shape &solid : solids.shapes) {
    if (!BRepCheck_Analyzer(solid).IsValid()) {
      throw std::runtime_error("solid " + std::to_string(number) + " of the STEP file is not a valid solid");
    }
    ++number;
  }
}

std::unique_ptr<OcctShapeList> solids_of(const TopoDS_Shape &shape) {
  auto solids = std::make_unique<OcctShapeList>();
  for (TopExp_Explorer explorer(shape, TopAbs_SOLID); explorer.More(); explorer.Next()) {
    if (solids->shapes.Size() >= static_cast<int>(kMaxStepShapes)) {
      throw std::runtime_error("the STEP file holds more than 10000 solids");
    }
    solids->shapes.Append(explorer.Current());
  }
  if (solids->shapes.IsEmpty()) {
    throw std::runtime_error("the STEP file contains no solids");
  }
  require_valid_solids(*solids);
  return solids;
}

} // namespace

std::size_t shape_list_size(const OcctShapeList &list) {
  return static_cast<std::size_t>(list.shapes.Size());
}

std::unique_ptr<OcctShape> shape_list_get(const OcctShapeList &list, std::size_t index) {
  return guarded([&] {
    if (index >= shape_list_size(list)) {
      throw std::invalid_argument("shape list index out of range");
    }
    std::size_t position = 0;
    for (const TopoDS_Shape &shape : list.shapes) {
      if (position++ == index) {
        return wrap(shape);
      }
    }
    throw std::logic_error("shape list index out of range");
  });
}

std::unique_ptr<OcctShapeList> read_step_file(rust::Str path) {
  return guarded([&] {
    silence_messages();
    STEPControl_Reader reader;
    require_unit("xstep.cascade.unit");
    if (reader.ReadFile(std::string(path).c_str()) != IFSelect_RetDone) {
      throw std::runtime_error("the file is not a readable STEP file");
    }
    if (reader.TransferRoots() < 1) {
      throw std::runtime_error("the STEP file contains nothing that can be imported");
    }
    return solids_of(reader.OneShape());
  });
}

void write_step_file(rust::Str path, const OcctShapeList &shapes) {
  guarded([&] {
    silence_messages();
    if (shapes.shapes.IsEmpty() || shapes.shapes.Size() > static_cast<int>(kMaxStepShapes)) {
      throw std::invalid_argument("a STEP file takes between 1 and 10000 shapes");
    }
    STEPControl_Writer writer;
    require_unit("write.step.unit");
    for (const TopoDS_Shape &shape : shapes.shapes) {
      if (writer.Transfer(shape, STEPControl_AsIs) != IFSelect_RetDone) {
        throw std::runtime_error("OpenCascade could not translate a shape to STEP");
      }
    }
    if (writer.Write(std::string(path).c_str()) != IFSelect_RetDone) {
      throw std::runtime_error("the STEP file could not be written");
    }
  });
}

} // namespace daidalos
