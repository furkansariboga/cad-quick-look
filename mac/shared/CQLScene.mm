#import "CQLScene.h"

#include <cmath>

// The data stays in the model, which the block keeps alive. No copies.
static NSData *borrow(CQLLoadedModel *owner, const void *bytes, size_t length) {
    return [[NSData alloc] initWithBytesNoCopy:(void *)bytes
                                        length:length
                                   deallocator:^(void *, NSUInteger) { (void)owner; }];
}

static SCNGeometrySource *vectors(NSData *data, SCNGeometrySourceSemantic semantic) {
    return [SCNGeometrySource geometrySourceWithData:data
                                            semantic:semantic
                                         vectorCount:(NSInteger)(data.length / 12)
                                     floatComponents:YES
                                 componentsPerVector:3
                                   bytesPerComponent:4
                                          dataOffset:0
                                          dataStride:12];
}

static SCNMaterial *material(NSColor *color) {
    SCNMaterial *m = [SCNMaterial material];
    m.lightingModelName = SCNLightingModelBlinn;
    m.diffuse.contents = [color colorWithAlphaComponent:1];
    m.specular.contents = [NSColor colorWithSRGBRed:0.22 green:0.22 blue:0.22 alpha:1];
    m.shininess = 0.35;
    m.doubleSided = YES;  // many mesh files have their triangles the wrong way round
    m.transparency = color.alphaComponent;
    m.writesToDepthBuffer = color.alphaComponent > 0.99;
    return m;
}

SCNNode *CQLMakeSurfaceNode(CQLLoadedModel *model) {
    CQLModelView v = model.view;
    NSMutableArray<SCNGeometrySource *> *sources = [NSMutableArray array];
    [sources addObject:vectors(borrow(model, v.positions, v.vertexCount * 12), SCNGeometrySourceSemanticVertex)];
    [sources addObject:vectors(borrow(model, v.normals, v.vertexCount * 12), SCNGeometrySourceSemanticNormal)];
    if (v.colors) {
        // SceneKit expects linear color components here.
        float linear[256];
        for (int i = 0; i < 256; ++i) {
            float c = (float)i / 255;
            linear[i] = c <= 0.04045f ? c / 12.92f : powf((c + 0.055f) / 1.055f, 2.4f);
        }
        NSMutableData *colors = [NSMutableData dataWithLength:v.vertexCount * 12];
        float *out = (float *)colors.mutableBytes;
        for (size_t i = 0; i < v.vertexCount * 3; ++i) out[i] = linear[v.colors[i]];
        [sources addObject:vectors(colors, SCNGeometrySourceSemanticColor)];
    }
    NSMutableArray<SCNGeometryElement *> *elements = [NSMutableArray array];
    NSMutableArray<SCNMaterial *> *materials = [NSMutableArray array];
    // Transparent parts go last, so that what is behind them is there already.
    for (int transparent = 0; transparent < 2; ++transparent)
        for (size_t i = 0; i < v.groupCount; ++i) {
            const CQLGroup &g = v.groups[i];
            if ((g.hasColor && g.rgba[3] < 253) != (transparent == 1)) continue;
            NSData *indices = borrow(model, v.indices + g.firstIndex, (size_t)g.indexCount * 4);
            [elements addObject:[SCNGeometryElement geometryElementWithData:indices
                                                              primitiveType:SCNGeometryPrimitiveTypeTriangles
                                                             primitiveCount:g.indexCount / 3
                                                              bytesPerIndex:4]];
            NSColor *color = v.colors ? NSColor.whiteColor : [NSColor colorWithSRGBRed:0.66 green:0.70 blue:0.75 alpha:1];
            if (g.hasColor)
                color = [NSColor colorWithSRGBRed:g.rgba[0] / 255.0
                                            green:g.rgba[1] / 255.0
                                             blue:g.rgba[2] / 255.0
                                            alpha:MAX(g.rgba[3] / 255.0, 0.15)];  // never invisible
            [materials addObject:material(color)];
        }
    SCNGeometry *geometry = [SCNGeometry geometryWithSources:sources elements:elements];
    geometry.materials = materials;
    return [SCNNode nodeWithGeometry:geometry];
}

SCNNode *CQLMakeEdgeNode(CQLLoadedModel *model) {
    CQLModelView v = model.view;
    if (v.edgeCount == 0 || v.edgeCount > UINT32_MAX / 2) return nil;
    NSMutableData *indices = [NSMutableData dataWithLength:v.edgeCount * 8];
    uint32_t *out = (uint32_t *)indices.mutableBytes;
    for (uint32_t i = 0; i < v.edgeCount * 2; ++i) out[i] = i;
    SCNGeometryElement *element = [SCNGeometryElement geometryElementWithData:indices
                                                                primitiveType:SCNGeometryPrimitiveTypeLine
                                                               primitiveCount:(NSInteger)v.edgeCount
                                                                bytesPerIndex:4];
    SCNGeometry *geometry = [SCNGeometry geometryWithSources:@[ vectors(borrow(model, v.edges, v.edgeCount * 24), SCNGeometrySourceSemanticVertex) ]
                                                    elements:@[ element ]];
    SCNMaterial *m = [SCNMaterial material];
    m.lightingModelName = SCNLightingModelConstant;
    m.diffuse.contents = [NSColor colorWithSRGBRed:0.10 green:0.11 blue:0.13 alpha:1];
    geometry.materials = @[ m ];
    return [SCNNode nodeWithGeometry:geometry];
}
