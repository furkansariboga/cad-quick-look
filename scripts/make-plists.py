#!/usr/bin/env python3
"""Writes the Info.plist files of the app, its two extensions, and the service
that each of them has for reading STEP, IGES and BREP files.

usage: make-plists.py <version> <output directory>

The list of file types is needed in three places, so it is kept here once.
"""
import plistlib
import sys

# Only shown in the About window.
DEVELOPER = 'Furkan "Asil" Sarıboğa'
YEAR = 2026  # of this version

ID = "io.github.furkansariboga.CADQuickLook"

# Extensions, a name, and the type identifiers that other apps declare for the
# same files. Quick Look compares identifiers literally, and macOS picks one of
# the declarations, so a preview needs all that are in use. To find the one of
# a file: mdls -name kMDItemContentType <file>
FORMATS = [
    ("step", "STEP 3D model", ["step", "stp", "p21"],
     ["com.bambulab.step", "com.shapr3d.step", "com.shapr3d.stp", "public.step", "org.iso.step", "a360.step"]),
    ("stpz", "Compressed STEP 3D model", ["stpz"], []),
    ("iges", "IGES 3D model", ["iges", "igs"], ["public.iges", "com.shapr3d.iges"]),
    ("brep", "Open CASCADE 3D model", ["brep", "brp"], []),
    ("3mf", "3MF 3D model", ["3mf"],
     ["com.bambulab.3mf", "com.shapr3d.3d-manufacturing.3mf", "com.turbozen.3mf", "org.3mf.3dmanufacturing"]),
    ("amf", "AMF 3D model", ["amf"], ["com.bambulab.amf"]),
    ("off", "OFF 3D model", ["off"], []),
]
# macOS declares these itself.
SYSTEM_TYPES = [
    "public.standard-tesselated-geometry-format",  # STL
    "public.geometry-definition-format",  # OBJ
    "public.polygon-file-format",  # PLY
]


def own(name):
    return f"io.github.furkansariboga.{name}"


def common(name, identifier, version, kind):
    return {
        "CFBundleDevelopmentRegion": "en",
        "CFBundleDisplayName": "CAD Quick Look",
        "CFBundleExecutable": name,
        "CFBundleIdentifier": identifier,
        "CFBundleInfoDictionaryVersion": "6.0",
        "CFBundleName": "CAD Quick Look",
        "CFBundlePackageType": kind,
        "CFBundleShortVersionString": version,
        "CFBundleSupportedPlatforms": ["MacOSX"],
        "CFBundleVersion": version,
        "LSMinimumSystemVersion": "10.15",
        "NSHumanReadableCopyright": "MIT License. Uses Open CASCADE Technology (LGPL 2.1).",
    }


def extension(name, version, point, principal, attributes):
    info = common(name, f"{ID}.{name}", version, "XPC!")
    info["NSExtension"] = {
        "NSExtensionPointIdentifier": point,
        "NSExtensionPrincipalClass": principal,
        "NSExtensionAttributes": attributes,
    }
    return info


def main():
    version, output = sys.argv[1:]
    types = SYSTEM_TYPES + [t for key, _, _, others in FORMATS for t in [own(key)] + others]
    app = common("CADQuickLook", ID, version, "APPL")
    app.update({
        "CFBundleIconFile": "AppIcon",
        "NSHumanReadableCopyright": f"© {YEAR} {DEVELOPER}",
        "LSApplicationCategoryType": "public.app-category.utilities",
        "NSHighResolutionCapable": True,
        "NSPrincipalClass": "NSApplication",
        "NSSupportsAutomaticGraphicsSwitching": True,
        "CFBundleDocumentTypes": [{
            "CFBundleTypeName": "CAD file",
            "CFBundleTypeRole": "Viewer",
            "LSHandlerRank": "Alternate",  # never becomes the default by itself
            "LSItemContentTypes": types,
        }],
        # Not public.3d-content: that would hand the files to Apple's viewer.
        "UTImportedTypeDeclarations": [{
            "UTTypeIdentifier": own(key),
            "UTTypeDescription": description,
            "UTTypeConformsTo": ["public.data"],
            "UTTypeTagSpecification": {"public.filename-extension": extensions},
        } for key, description, extensions, _ in FORMATS],
    })
    plists = {
        "App": app,
        "Preview": extension("Preview", version, "com.apple.quicklook.preview", "PreviewViewController",
                             {"QLSupportedContentTypes": types, "QLSupportsSearchableItems": False}),
        "Thumbnail": extension("Thumbnail", version, "com.apple.quicklook.thumbnail", "ThumbnailProvider",
                               {"QLSupportedContentTypes": types, "QLThumbnailMinimumDimension": 16}),
    }
    for name, owner in (("App", ID), ("Preview", f"{ID}.Preview"), ("Thumbnail", f"{ID}.Thumbnail")):
        service = common("Reader", f"{owner}.Reader", version, "XPC!")
        service["XPCService"] = {"ServiceType": "Application"}
        plists[f"{name}Reader"] = service
    for name, content in plists.items():
        with open(f"{output}/{name}-Info.plist", "wb") as f:
            plistlib.dump(content, f)


main()
