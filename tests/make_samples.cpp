// Writes the sample part in several formats: make-samples <directory>
// A colored assembly: a plate with holes and a boss, and two pins that are
// instances of one shape, the second of them turned.
#include "cad_core.h"

#include <cstdio>
#include <cstring>
#include <fstream>
#include <string>
#include <sys/stat.h>
#include <vector>

#include <zlib.h>

#include <BRepAlgoAPI_Cut.hxx>
#include <BRepBuilderAPI_MakeEdge.hxx>
#include <BRepBuilderAPI_MakeFace.hxx>
#include <BRep_Builder.hxx>
#include <Geom_Plane.hxx>
#include <Precision.hxx>
#include <TopoDS_Compound.hxx>
#include <TopoDS_Face.hxx>
#include <gp_Pln.hxx>
#include <BRepAlgoAPI_Fuse.hxx>
#include <BRepPrimAPI_MakeBox.hxx>
#include <BRepPrimAPI_MakeCone.hxx>
#include <BRepPrimAPI_MakeCylinder.hxx>
#include <BRepPrimAPI_MakeSphere.hxx>
#include <BRepTools.hxx>
#include <BinTools.hxx>
#include <IGESCAFControl_Writer.hxx>
#include <IGESData_IGESModel.hxx>
#include <Interface_Static.hxx>
#include <STEPCAFControl_Writer.hxx>
#include <TDocStd_Document.hxx>
#include <XCAFApp_Application.hxx>
#include <XCAFDoc_ColorTool.hxx>
#include <XCAFDoc_DocumentTool.hxx>
#include <XCAFDoc_ShapeTool.hxx>
#include <gp_Ax2.hxx>

static gp_Ax2 at(double x, double y, double z) { return gp_Ax2(gp_Pnt(x, y, z), gp::DZ()); }

static TopoDS_Shape makePlate() {
    TopoDS_Shape s = BRepPrimAPI_MakeBox(80, 50, 10).Shape();
    s = BRepAlgoAPI_Fuse(s, BRepPrimAPI_MakeCone(at(40, 25, 10), 18, 14, 20).Shape()).Shape();
    s = BRepAlgoAPI_Cut(s, BRepPrimAPI_MakeCylinder(at(40, 25, -1), 9, 40).Shape()).Shape();
    for (int i = 0; i < 4; ++i)
        s = BRepAlgoAPI_Cut(s, BRepPrimAPI_MakeCylinder(at(i & 1 ? 70 : 10, i & 2 ? 40 : 10, -1), 4, 12).Shape()).Shape();
    return s;
}

template <class T>
static void put(std::string& s, T v) {
    char b[sizeof v];
    std::memcpy(b, &v, sizeof v);
    s.append(b, sizeof v);
}
static bool save(const std::string& path, const std::string& data) { return bool(std::ofstream(path, std::ios::binary) << data); }

static std::string zip(const std::vector<std::pair<std::string, std::string>>& members) {
    std::string out, directory;
    for (const auto& m : members) {
        std::string common;
        put<uint16_t>(common, 20), put<uint32_t>(common, 0), put<uint16_t>(common, 0), put<uint16_t>(common, 0x21);
        put<uint32_t>(common, uint32_t(crc32(0, reinterpret_cast<const Bytef*>(m.second.data()), uInt(m.second.size()))));
        put<uint32_t>(common, uint32_t(m.second.size())), put<uint32_t>(common, uint32_t(m.second.size()));
        put<uint16_t>(common, uint16_t(m.first.size())), put<uint16_t>(common, 0);
        directory += "PK\1\2" + std::string("\x14\0", 2) + common + std::string(10, '\0');
        put<uint32_t>(directory, uint32_t(out.size()));
        directory += m.first;
        out += "PK\3\4" + common + m.first + m.second;
    }
    std::string end("PK\5\6\0\0\0\0", 8);
    put<uint16_t>(end, uint16_t(members.size())), put<uint16_t>(end, uint16_t(members.size()));
    put<uint32_t>(end, uint32_t(directory.size())), put<uint32_t>(end, uint32_t(out.size())), put<uint16_t>(end, 0);
    return out + directory + end;
}

int main(int argc, char** argv) {
    if (argc != 2) return 64;
    std::string base = std::string(argv[1]) + "/";
    mkdir(argv[1], 0755);

    Handle(XCAFApp_Application) application = XCAFApp_Application::GetApplication();
    Handle(TDocStd_Document) document;
    application->NewDocument("BinXCAF", document);
    Handle(XCAFDoc_ShapeTool) shapes = XCAFDoc_DocumentTool::ShapeTool(document->Main());
    Handle(XCAFDoc_ColorTool) colors = XCAFDoc_DocumentTool::ColorTool(document->Main());
    TDF_Label plate = shapes->AddShape(makePlate(), false);
    TDF_Label pin = shapes->AddShape(BRepAlgoAPI_Fuse(BRepPrimAPI_MakeCylinder(4, 24).Shape(), BRepPrimAPI_MakeSphere(gp_Pnt(0, 0, 24), 6).Shape()).Shape(), false);
    colors->SetColor(plate, Quantity_Color(0.25, 0.50, 0.75, Quantity_TOC_sRGB), XCAFDoc_ColorSurf);
    colors->SetColor(pin, Quantity_Color(0.95, 0.55, 0.15, Quantity_TOC_sRGB), XCAFDoc_ColorSurf);
    TDF_Label assembly = shapes->NewShape();
    shapes->AddComponent(assembly, plate, TopLoc_Location());
    gp_Trsf move, turn;
    move.SetTranslation(gp_Vec(10, 10, 0));
    turn.SetRotation(gp_Ax1(gp_Pnt(0, 0, 0), gp::DY()), M_PI / 2);
    turn.SetTranslationPart(gp_Vec(80, 25, 6));
    shapes->AddComponent(assembly, pin, TopLoc_Location(move));
    shapes->AddComponent(assembly, pin, TopLoc_Location(turn));
    shapes->UpdateAssemblies();
    TopoDS_Shape whole = XCAFDoc_ShapeTool::GetShape(assembly);

    bool ok = true;
    STEPCAFControl_Writer step;
    ok = ok && step.Transfer(document, STEPControl_AsIs) && step.Write((base + "bracket.step").c_str()) == IFSelect_RetDone;
    IGESCAFControl_Writer iges;
    Interface_Static::SetCVal("write.iges.header.author", "CAD Quick Look");  // not the user's name
    iges.Model()->ApplyStatic("author");
    ok = ok && iges.Transfer(document) && iges.Write((base + "bracket.igs").c_str());
    ok = ok && BRepTools::Write(whole, (base + "bracket.brep").c_str());
    ok = ok && BinTools::Write(whole, (base + "bracket-binary.brep").c_str());
    if (!ok) return 1;

    for (const char* names : {"bracket.step\0bracket.stpz", "bracket.igs\0packed.igs"}) {
        std::ifstream in(base + names, std::ios::binary);
        std::string text((std::istreambuf_iterator<char>(in)), {});
        gzFile gz = gzopen((base + (names + std::strlen(names) + 1)).c_str(), "wb");
        gzwrite(gz, text.data(), unsigned(text.size()));
        gzclose(gz);
    }

    // Unusual files, for tests: a box in 10000 groups, and one next to a face or an edge without end.
    {
        BRep_Builder builder;
        TopoDS_Shape box = BRepPrimAPI_MakeBox(10., 20., 30.).Shape(), nested = box;
        for (int i = 0; i < 10000; ++i) {
            TopoDS_Compound outer;
            builder.MakeCompound(outer);
            builder.Add(outer, nested);
            nested = outer;
        }
        BRepTools::Write(nested, (base + "nested.brep").c_str());
        TopoDS_Compound both;
        builder.MakeCompound(both);
        builder.Add(both, box);
        Handle(Geom_Plane) plane = new Geom_Plane(gp_Pln());
        builder.Add(both, BRepBuilderAPI_MakeFace(plane, 0., Precision::Infinite(), 0., 10., 1e-7).Face());
        BRepTools::Write(both, (base + "endless.brep").c_str());
        builder.MakeCompound(both);
        builder.Add(both, box);
        builder.Add(both, BRepBuilderAPI_MakeEdge(gp_Pnt(0, 0, 0), gp_Pnt(1e50, 0, 0)).Edge());
        BRepTools::Write(both, (base + "endless-edge.brep").c_str());
    }

    // The mesh formats, from what the core makes of the STEP file.
    CQLModel* model;
    char error[256] = "";
    if (cql_model_load((base + "bracket.step").c_str(), nullptr, nullptr, &model, error, sizeof error) != CQLLoaded) {
        std::fprintf(stderr, "%s\n", error);
        return 1;
    }
    CQLModelView v;
    cql_model_view(model, &v);
    std::string stl("CAD Quick Look sample");
    stl.resize(80);
    put<uint32_t>(stl, uint32_t(v.indexCount / 3));
    std::string obj = "# CAD Quick Look sample\n", vertices, triangles, materials;
    char line[256];
    for (size_t i = 0; i < v.vertexCount; ++i) {
        const float* p = v.positions + i * 3;
        std::snprintf(line, sizeof line, "v %.5f %.5f %.5f\n", p[0], p[2], -p[1]);
        obj += line;
        std::snprintf(line, sizeof line, "<vertex x=\"%.5f\" y=\"%.5f\" z=\"%.5f\"/>", p[0], p[1], p[2]);
        vertices += line;
    }
    for (size_t g = 0; g < v.groupCount; ++g) {
        std::snprintf(line, sizeof line, "<base name=\"c%zu\" displaycolor=\"#%02X%02X%02X\"/>", g, v.groups[g].rgba[0], v.groups[g].rgba[1], v.groups[g].rgba[2]);
        materials += line;
        for (uint32_t i = v.groups[g].firstIndex; i < v.groups[g].firstIndex + v.groups[g].indexCount; i += 3) {
            const uint32_t* t = v.indices + i;
            stl.append(12, '\0');
            for (int k = 0; k < 3; ++k) stl.append(reinterpret_cast<const char*>(v.positions + size_t(t[k]) * 3), 12);
            stl.append(2, '\0');
            std::snprintf(line, sizeof line, "f %u %u %u\n", t[0] + 1, t[1] + 1, t[2] + 1);
            obj += line;
            std::snprintf(line, sizeof line, "<triangle v1=\"%u\" v2=\"%u\" v3=\"%u\" pid=\"1\" p1=\"%zu\"/>", t[0], t[1], t[2], g);
            triangles += line;
        }
    }
    cql_model_free(model);
    std::string xml = "<?xml version=\"1.0\" encoding=\"UTF-8\"?>\n<model unit=\"millimeter\" xml:lang=\"en-US\" "
                      "xmlns=\"http://schemas.microsoft.com/3dmanufacturing/core/2015/02\"><resources><basematerials id=\"1\">" +
                      materials + "</basematerials><object id=\"2\" type=\"model\" pid=\"1\" pindex=\"0\"><mesh><vertices>" + vertices +
                      "</vertices><triangles>" + triangles + "</triangles></mesh></object></resources><build><item objectid=\"2\"/></build></model>";
    ok = save(base + "bracket.stl", stl) && save(base + "bracket.obj", obj) &&
         save(base + "bracket.3mf",
              zip({{"[Content_Types].xml",
                    "<?xml version=\"1.0\" encoding=\"UTF-8\"?>\n<Types xmlns=\"http://schemas.openxmlformats.org/package/2006/content-types\">"
                    "<Default Extension=\"rels\" ContentType=\"application/vnd.openxmlformats-package.relationships+xml\"/>"
                    "<Default Extension=\"model\" ContentType=\"application/vnd.ms-package.3dmanufacturing-3dmodel+xml\"/></Types>"},
                   {"_rels/.rels",
                    "<?xml version=\"1.0\" encoding=\"UTF-8\"?>\n<Relationships xmlns=\"http://schemas.openxmlformats.org/package/2006/relationships\">"
                    "<Relationship Target=\"/3D/3dmodel.model\" Id=\"rel0\" Type=\"http://schemas.microsoft.com/3dmanufacturing/2013/01/3dmodel\"/></Relationships>"},
                   {"3D/3dmodel.model", xml}}));
    return ok ? 0 : 1;
}
