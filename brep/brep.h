// What the Rust core calls to read STEP, IGES and BREP files. Doesn't throw.
#pragma once

#include <stdbool.h>
#include <stddef.h>
#include <stdint.h>

#ifdef __cplusplus
extern "C" {
#endif

typedef struct {
    uint32_t firstIndex, indexCount;
    uint8_t hasColor;
    uint8_t rgba[4];
} CQLBrepGroup;

typedef struct {
    const float *positions;  // x y z, relative to origin
    const float *normals;
    size_t vertexCount;
    const uint32_t *indices;
    size_t indexCount;
    const CQLBrepGroup *groups;
    size_t groupCount;
    const float *edges;  // x y z x y z per segment
    size_t edgeCount;
    double origin[3];
    void *owner;
} CQLBrepMesh;

enum { CQLBrepStep = 0, CQLBrepIges = 1, CQLBrepNative = 2 };
enum { CQLBrepOk = 0, CQLBrepFailed = 1, CQLBrepCancelled = 2 };

// IGES is read from `path`, the others from `data`. `error` receives a static string.
int cql_brep_load(const char *data, size_t size, const char *path, int format, size_t maxTriangles,
                  bool (*cancelled)(void *), void *context, CQLBrepMesh *mesh, const char **error);
void cql_brep_free(CQLBrepMesh *mesh);

#ifdef __cplusplus
}
#endif
