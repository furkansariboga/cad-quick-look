// STEP, IGES and BREP files, through Open CASCADE Technology.
#include "brep.h"

#include <algorithm>
#include <atomic>
#include <cmath>
#include <cstring>
#include <istream>
#include <map>
#include <memory>
#include <mutex>
#include <stdexcept>
#include <streambuf>
#include <vector>

#include <signal.h>

#include <BRepBndLib.hxx>
#include <BRepLib_ToolTriangulatedShape.hxx>
#include <BRepMesh_IncrementalMesh.hxx>
#include <BRepTools.hxx>
#include <BRep_Builder.hxx>
#include <BRep_Tool.hxx>
#include <BinTools.hxx>
#include <Bnd_Box.hxx>
#include <IGESCAFControl_Reader.hxx>
#include <IGESData_IGESModel.hxx>
#include <Interface_Static.hxx>
#include <Message.hxx>
#include <Message_Messenger.hxx>
#include <Message_ProgressIndicator.hxx>
#include <OSD.hxx>
#include <Poly_Polygon3D.hxx>
#include <Poly_PolygonOnTriangulation.hxx>
#include <Poly_Triangulation.hxx>
#include <STEPCAFControl_Reader.hxx>
#include <Standard_ErrorHandler.hxx>
#include <Standard_Failure.hxx>
#include <TDF_LabelSequence.hxx>
#include <TDocStd_Document.hxx>
#include <TransferBRep.hxx>
#include <Transfer_TransientProcess.hxx>
#include <TopExp.hxx>
#include <TopExp_Explorer.hxx>
#include <TopTools_IndexedMapOfShape.hxx>
#include <TopoDS.hxx>
#include <TopoDS_Iterator.hxx>
#include <XCAFApp_Application.hxx>
#include <XCAFDoc_DocumentTool.hxx>
#include <XCAFDoc_ShapeTool.hxx>
#include <XCAFPrs.hxx>
#include <XCAFPrs_Style.hxx>
#include <XSControl_TransferReader.hxx>
#include <XSControl_WorkSession.hxx>

namespace {

struct LoadError {
    const char* message;  // static
};
struct Cancelled {};

struct Options {
    bool (*cancelled)(void*);
    void* context;
    size_t maxTriangles;
    bool isCancelled() const { return cancelled && cancelled(context); }
};

struct Color {
    uint8_t r = 0, g = 0, b = 0, a = 255;
};
uint8_t colorByte(double unit) { return uint8_t(unit <= 0 ? 0 : unit >= 1 ? 255 : unit * 255 + 0.5); }

struct Mesh {
    std::vector<float> positions, normals, edges;
    std::vector<uint32_t> indices;
    std::vector<CQLBrepGroup> groups;
    double origin[3] = {0, 0, 0};
    size_t vertexCount() const { return positions.size() / 3; }
};

// The data exchange part of OCCT keeps global state.
std::mutex& globalLock() {
    static std::mutex m;
    return m;
}

// Broken references in a file make OCCT read through null pointers. It can turn
// the signal into an exception, which is what its own applications do. The
// handlers are only in place while a file is being read.
class SignalsAsExceptions {
public:
    SignalsAsExceptions() {
        for (size_t i = 0; i < kCount; ++i) sigaction(kSignals[i], nullptr, &saved_[i]);
        OSD::SetSignal(false);
        for (size_t i = kKept; i < kCount; ++i) sigaction(kSignals[i], &saved_[i], nullptr);
    }
    ~SignalsAsExceptions() {
        for (size_t i = 0; i < kKept; ++i) sigaction(kSignals[i], &saved_[i], nullptr);
    }

private:
    static constexpr int kSignals[] = {SIGSEGV, SIGBUS, SIGFPE, SIGILL, SIGSYS, SIGHUP, SIGINT, SIGQUIT};
    static constexpr size_t kCount = 8, kKept = 5;  // the others are none of our business
    struct sigaction saved_[kCount];
};

struct MemoryBuffer : std::streambuf {
    MemoryBuffer(const char* data, size_t size) {
        char* p = const_cast<char*>(data);
        setg(p, p, p + size);
    }
    pos_type seekoff(off_type off, std::ios_base::seekdir dir, std::ios_base::openmode) override {
        off_type from = dir == std::ios_base::beg ? 0 : dir == std::ios_base::cur ? gptr() - eback() : egptr() - eback();
        off_type to = from + off;
        if (to < 0 || to > egptr() - eback()) return pos_type(off_type(-1));
        setg(eback(), eback() + to, egptr());
        return pos_type(to);
    }
    pos_type seekpos(pos_type p, std::ios_base::openmode m) override { return seekoff(off_type(p), std::ios_base::beg, m); }
};

class CancelIndicator : public Message_ProgressIndicator {
public:
    explicit CancelIndicator(const Options& o) : options_(o) {}
    Standard_Boolean UserBreak() override { return options_.isCancelled(); }
    void Show(const Message_ProgressScope&, const Standard_Boolean) override {}

private:
    Options options_;
};

struct Style {
    bool hasColor = false;
    bool visible = true;
    Color color;
};

class Tessellator {
public:
    Tessellator(const Options& options, const gp_Pnt& origin) : options_(options) {
        origin.Coord(model_.origin[0], model_.origin[1], model_.origin[2]);
    }

    void add(const TopoDS_Shape& shape, const XCAFPrs_IndexedDataMapOfShapeStyle& styles) { visit(shape, styles, Style()); }

    std::unique_ptr<Mesh> finish() {
        if (triangles_.empty() && model_.edges.empty()) throw LoadError{"The file has no surfaces to show."};
        for (const auto& t : triangles_) {
            CQLBrepGroup g;
            g.hasColor = t.first >= 0;
            for (int k = 0; k < 4; ++k) g.rgba[k] = uint8_t(t.first >> (24 - 8 * k));
            g.firstIndex = uint32_t(model_.indices.size());
            g.indexCount = uint32_t(t.second.size());
            model_.indices.insert(model_.indices.end(), t.second.begin(), t.second.end());
            model_.groups.push_back(g);
        }
        return std::make_unique<Mesh>(std::move(model_));
    }

private:
    void visit(const TopoDS_Shape& shape, const XCAFPrs_IndexedDataMapOfShapeStyle& styles, Style style) {
        XCAFPrs_Style own;
        if (styles.FindFromKey(shape, own)) {
            if (!own.IsVisible()) style.visible = false;
            if (own.IsSetColorSurf()) {
                const Quantity_ColorRGBA& c = own.GetColorSurfRGBA();
                double r, g, b;
                c.GetRGB().Values(r, g, b, Quantity_TOC_sRGB);
                style.hasColor = true;
                style.color = {colorByte(r), colorByte(g), colorByte(b), colorByte(c.Alpha())};
            }
        }
        if (!style.visible) return;
        if (shape.ShapeType() == TopAbs_FACE) return addFace(TopoDS::Face(shape), style);
        if (shape.ShapeType() == TopAbs_EDGE) return addFreeEdge(TopoDS::Edge(shape));
        for (TopoDS_Iterator i(shape); i.More(); i.Next()) visit(i.Value(), styles, style);
    }

    void addPoint(std::vector<float>& to, const gp_Pnt& p) {
        to.push_back(float(p.X() - model_.origin[0]));
        to.push_back(float(p.Y() - model_.origin[1]));
        to.push_back(float(p.Z() - model_.origin[2]));
    }

    void addFace(const TopoDS_Face& face, const Style& style) {
        if (options_.isCancelled()) throw Cancelled{};
        TopLoc_Location location;
        const Handle(Poly_Triangulation)& mesh = BRep_Tool::Triangulation(face, location);
        if (mesh.IsNull() || mesh->NbTriangles() == 0) return;
        if (!mesh->HasNormals()) BRepLib_ToolTriangulatedShape::ComputeNormals(face, mesh);
        count_ += size_t(mesh->NbTriangles());
        if (count_ > options_.maxTriangles || model_.vertexCount() + size_t(mesh->NbNodes()) >= UINT32_MAX)
            throw LoadError{"The model has too many triangles to preview."};

        const gp_Trsf& t = location.Transformation();
        bool reversed = face.Orientation() == TopAbs_REVERSED;
        // A reversed face looks the other way; a mirrored one swaps the winding only.
        bool swap = reversed != t.IsNegative();
        uint32_t base = uint32_t(model_.vertexCount());
        for (int i = 1; i <= mesh->NbNodes(); ++i) {
            addPoint(model_.positions, mesh->Node(i).Transformed(t));
            gp_Dir n = mesh->Normal(i).Transformed(t);
            double s = reversed ? -1 : 1;
            model_.normals.push_back(float(n.X() * s));
            model_.normals.push_back(float(n.Y() * s));
            model_.normals.push_back(float(n.Z() * s));
        }
        const Color& c = style.color;
        int64_t key = style.hasColor ? int64_t(uint32_t(c.r) << 24 | uint32_t(c.g) << 16 | uint32_t(c.b) << 8 | c.a) : -1;
        std::vector<uint32_t>& out = triangles_[key];
        for (int i = 1; i <= mesh->NbTriangles(); ++i) {
            int a, b, d;
            mesh->Triangle(i).Get(a, b, d);
            out.push_back(base + uint32_t(a - 1));
            out.push_back(base + uint32_t((swap ? d : b) - 1));
            out.push_back(base + uint32_t((swap ? b : d) - 1));
        }
        alignNormals(base, out, out.size() - size_t(mesh->NbTriangles()) * 3);
        for (TopExp_Explorer e(face, TopAbs_EDGE); e.More(); e.Next()) {
            const TopoDS_Edge& edge = TopoDS::Edge(e.Current());
            // The seam of a cylinder is not an edge that anyone wants to see.
            if (BRep_Tool::Degenerated(edge) || BRep_Tool::IsClosed(edge, face)) continue;
            int known = edges_.Extent();
            if (edges_.Add(edge) <= known) continue;
            const Handle(Poly_PolygonOnTriangulation)& line = BRep_Tool::PolygonOnTriangulation(edge, mesh, location);
            if (line.IsNull()) continue;
            for (int i = 1; i < line->NbNodes(); ++i) {
                addPoint(model_.edges, mesh->Node(line->Node(i)).Transformed(t));
                addPoint(model_.edges, mesh->Node(line->Node(i + 1)).Transformed(t));
            }
        }
    }

    // For some surfaces from IGES files, the calculated normals point the other
    // way than the triangles. The triangles are right.
    void alignNormals(uint32_t base, const std::vector<uint32_t>& triangles, size_t first) {
        std::vector<gp_XYZ> sums(model_.vertexCount() - base);
        auto point = [&](uint32_t i) {
            const float* p = &model_.positions[size_t(i) * 3];
            return gp_XYZ(p[0], p[1], p[2]);
        };
        for (size_t t = first; t < triangles.size(); t += 3) {
            gp_XYZ a = point(triangles[t]);
            gp_XYZ n = (point(triangles[t + 1]) - a) ^ (point(triangles[t + 2]) - a);
            for (size_t k = 0; k < 3; ++k) sums[triangles[t + k] - base] += n;
        }
        for (size_t i = 0; i < sums.size(); ++i) {
            float* n = &model_.normals[(base + i) * 3];
            if (sums[i] * gp_XYZ(n[0], n[1], n[2]) < 0)
                for (int k = 0; k < 3; ++k) n[k] = -n[k];
        }
    }

    void addFreeEdge(const TopoDS_Edge& edge) {
        TopLoc_Location location;
        const Handle(Poly_Polygon3D)& line = BRep_Tool::Polygon3D(edge, location);
        if (line.IsNull()) return;
        for (int i = 1; i < line->NbNodes(); ++i) {
            addPoint(model_.edges, line->Nodes().Value(i).Transformed(location));
            addPoint(model_.edges, line->Nodes().Value(i + 1).Transformed(location));
        }
    }

    Options options_;
    Mesh model_;
    std::map<int64_t, std::vector<uint32_t>> triangles_;  // by color, -1 is "none"
    TopTools_IndexedMapOfShape edges_;
    size_t count_ = 0;
};

struct Part {
    TopoDS_Shape shape;
    XCAFPrs_IndexedDataMapOfShapeStyle styles;
};

// STEP and IGES go through a document, because that is where the colors are.
template <class Reader>
void transfer(Reader& reader, std::vector<Part>& parts, const Handle(CancelIndicator)& progress) {
    reader.SetColorMode(true);
    reader.SetNameMode(false);
    reader.SetLayerMode(true);  // hidden layers
    Handle(XCAFApp_Application) application = XCAFApp_Application::GetApplication();
    Handle(TDocStd_Document) document;
    application->NewDocument("BinXCAF", document);
    std::unique_ptr<Handle(TDocStd_Document), void (*)(Handle(TDocStd_Document)*)> close(
        &document, [](Handle(TDocStd_Document)* d) { XCAFApp_Application::GetApplication()->Close(*d); });
    if (!reader.Transfer(document, progress->Start())) {
        if (progress->UserBreak()) throw Cancelled{};
        throw LoadError{"The file has no geometry that can be shown."};
    }
    TDF_LabelSequence labels;
    XCAFDoc_DocumentTool::ShapeTool(document->Main())->GetFreeShapes(labels);
    for (TDF_LabelSequence::Iterator i(labels); i.More(); i.Next()) {
        Part part;
        if (!XCAFDoc_ShapeTool::GetShape(i.Value(), part.shape) || part.shape.IsNull()) continue;
        XCAFPrs::CollectStyleSettings(i.Value(), TopLoc_Location(), part.styles);
        parts.push_back(part);
    }
}

// The IGES reader loses the color of the faces that it replaces with repaired
// ones. Such a face gets the color of its group, if the other faces agree on it.
void addIgesColors(IGESCAFControl_Reader& reader, std::vector<Part>& parts) {
    Handle(IGESData_IGESModel) model = Handle(IGESData_IGESModel)::DownCast(reader.WS()->Model());
    const Handle(Transfer_TransientProcess)& process = reader.WS()->TransferReader()->TransientProcess();
    std::vector<TopTools_IndexedMapOfShape> groups;
    for (int i = 1; !model.IsNull() && i <= model->NbEntities(); ++i) {
        Handle(Transfer_Binder) binder = process->Find(model->Value(i));
        if (binder.IsNull()) continue;
        TopoDS_Shape shape = TransferBRep::ShapeResult(binder);
        if (shape.IsNull() || shape.ShapeType() >= TopAbs_FACE) continue;
        groups.emplace_back();
        TopExp::MapShapes(shape, TopAbs_FACE, groups.back());
    }
    // The smallest groups know best.
    std::stable_sort(groups.begin(), groups.end(), [](const TopTools_IndexedMapOfShape& a, const TopTools_IndexedMapOfShape& b) { return a.Extent() < b.Extent(); });
    for (Part& part : parts)
        for (const TopTools_IndexedMapOfShape& group : groups) {
            XCAFPrs_Style style, other;
            int found = 0;
            bool agree = true;
            for (int i = 1; i <= group.Extent() && agree; ++i) {
                if (!part.styles.FindFromKey(group(i), other) || !other.IsSetColorSurf()) continue;
                if (found++ == 0) style = other;
                agree = style.GetColorSurfRGBA() == other.GetColorSurfRGBA();
            }
            if (!found || !agree) continue;
            for (int i = 1; i <= group.Extent(); ++i)
                if (!part.styles.Contains(group(i))) part.styles.Add(group(i), style);
        }
}

std::unique_ptr<Mesh> read(const char* data, size_t size, const char* path, int format, const Options& options) {
    Handle(CancelIndicator) progress = new CancelIndicator(options);
    std::vector<Part> parts;
    MemoryBuffer buffer(data, size);
    std::istream stream(&buffer);
    if (format == CQLBrepStep) {
        STEPCAFControl_Reader reader;
        reader.SetGDTMode(false);
        reader.SetMatMode(false);
        reader.SetPropsMode(false);
        if (reader.ReadStream("model", stream) != IFSelect_RetDone) throw LoadError{"This is not a valid STEP file."};
        transfer(reader, parts, progress);
    } else if (format == CQLBrepIges) {
        IGESCAFControl_Reader reader;
        if (reader.ReadFile(path) != IFSelect_RetDone) throw LoadError{"This is not a valid IGES file."};
        reader.SetReadVisible(true);
        transfer(reader, parts, progress);
        addIgesColors(reader, parts);
    } else {
        Part part;
        BRep_Builder builder;
        // At the end of a truncated file, OCCT waits forever for the next keyword.
        stream.exceptions(std::ios::failbit | std::ios::badbit);
        static const char binary[] = "Open CASCADE Topology V";
        size_t head = std::min<size_t>(size, 64);
        bool isBinary = std::search(data, data + head, binary, binary + sizeof binary - 1) != data + head;
        if (isBinary) BinTools::Read(part.shape, stream, progress->Start());
        else BRepTools::Read(part.shape, stream, builder, progress->Start());
        if (part.shape.IsNull()) throw LoadError{"This is not a valid BREP file."};
        parts.push_back(part);
    }
    if (progress->UserBreak()) throw Cancelled{};

    Bnd_Box box;
    for (const Part& p : parts) BRepBndLib::Add(p.shape, box, false);
    if (box.IsVoid()) throw LoadError{"The file has no surfaces to show."};
    double x0, y0, z0, x1, y1, z1;
    box.Get(x0, y0, z0, x1, y1, z1);
    double diagonal = gp_Pnt(x0, y0, z0).Distance(gp_Pnt(x1, y1, z1));
    if (!(diagonal > 0) || !std::isfinite(diagonal) || diagonal > 1e12) diagonal = 100;

    IMeshTools_Parameters parameters;
    parameters.Deflection = diagonal * 0.0008;
    parameters.Angle = 0.3;
    parameters.InParallel = true;
    Tessellator tessellator(options, gp_Pnt((x0 + x1) / 2, (y0 + y1) / 2, (z0 + z1) / 2));
    for (const Part& p : parts) {
        BRepMesh_IncrementalMesh mesher(p.shape, parameters, progress->Start());
        if (progress->UserBreak()) throw Cancelled{};
        tessellator.add(p.shape, p.styles);
    }
    return tessellator.finish();
}

}  // namespace

int cql_brep_load(const char* data, size_t size, const char* path, int format, size_t maxTriangles,
                  bool (*cancelled)(void*), void* context, CQLBrepMesh* mesh, const char** error) {
    try {
        std::lock_guard<std::mutex> lock(globalLock());
        static const bool quiet = (Message::DefaultMessenger()->ChangePrinters().Clear(), true);
        (void)quiet;
        SignalsAsExceptions signals;
        OCC_CATCH_SIGNALS
        std::unique_ptr<Mesh> m = read(data, size, path, format, {cancelled, context, maxTriangles});
        mesh->positions = m->positions.data();
        mesh->normals = m->normals.data();
        mesh->vertexCount = m->vertexCount();
        mesh->indices = m->indices.data();
        mesh->indexCount = m->indices.size();
        mesh->groups = m->groups.data();
        mesh->groupCount = m->groups.size();
        mesh->edges = m->edges.data();
        mesh->edgeCount = m->edges.size() / 6;
        std::copy(m->origin, m->origin + 3, mesh->origin);
        mesh->owner = m.release();
        return CQLBrepOk;
    } catch (const Cancelled&) {
        return CQLBrepCancelled;
    } catch (const LoadError& e) {
        *error = e.message;
    } catch (const std::bad_alloc&) {
        *error = "The model is too large for the available memory.";
    } catch (...) {  // Standard_Failure, and whatever else the library throws
        *error = "The geometry in this file is damaged.";
    }
    return CQLBrepFailed;
}

void cql_brep_free(CQLBrepMesh* mesh) {
    delete static_cast<Mesh*>(mesh->owner);
    mesh->owner = nullptr;
}
