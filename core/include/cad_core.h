// The C interface of the Rust core. Nothing here throws or unwinds.
#pragma once

#include <stdbool.h>
#include <stddef.h>
#include <stdint.h>

#ifdef __cplusplus
extern "C" {
#endif

typedef struct CQLModel CQLModel;
typedef struct CQLCamera CQLCamera;

typedef struct {
    uint32_t firstIndex, indexCount;
    bool hasColor;  // false: use a default material
    uint8_t rgba[4];
} CQLGroup;

// Borrowed from the model: valid until cql_model_free.
typedef struct {
    const float *positions;  // x y z, relative to center
    const float *normals;    // x y z
    const uint8_t *colors;   // r g b per vertex, or NULL
    size_t vertexCount;
    const uint32_t *indices;
    size_t indexCount;
    const CQLGroup *groups;
    size_t groupCount;
    const float *edges;  // x y z x y z per line segment
    size_t edgeCount;
    double center[3], size[3];
    const char *unit;  // UTF-8, never NULL
    bool yUp;
} CQLModelView;

// Can be called on any thread.
typedef bool (*CQLCancelled)(void *context);

typedef enum { CQLLoaded = 0, CQLFailed = 1, CQLCancelledByCaller = 2 } CQLStatus;

// Starts the program in ../../reader for one file, and ends it. Without them, the
// core runs `cad-reader` next to the current program. `start` returns NULL when it
// fails. The core closes the files. Call this once, before anything is loaded.
typedef void *(*CQLStartReader)(const char *format, uint64_t maxTriangles, int input, int output);
typedef void (*CQLStopReader)(void *reader);
void cql_use_reader(CQLStartReader start, CQLStopReader stop, double maxSeconds);

// Writes a message for the user to `error` when it fails. `cancelled` can be NULL.
CQLStatus cql_model_load(const char *path, CQLCancelled cancelled, void *context, CQLModel **model, char *error,
                         size_t errorSize);
void cql_model_view(const CQLModel *model, CQLModelView *view);
void cql_model_free(CQLModel *model);

// Fills width * height * 4 bytes with premultiplied RGBA, top row first.
bool cql_model_thumbnail(const CQLModel *model, uint32_t width, uint32_t height, uint8_t *pixels, size_t size);

typedef enum { CQLViewIso, CQLViewFront, CQLViewBack, CQLViewLeft, CQLViewRight, CQLViewTop, CQLViewBottom } CQLStandardView;

// Screen coordinates are in points from the center of the view, y pointing up.
CQLCamera *cql_camera_new(void);
void cql_camera_free(CQLCamera *camera);
void cql_camera_set_model(CQLCamera *camera, const CQLModel *model);
void cql_camera_set_viewport(CQLCamera *camera, double width, double height);
void cql_camera_set_standard_view(CQLCamera *camera, CQLStandardView view);
void cql_camera_fit(CQLCamera *camera);
// Decides what the next rotations turn around: the surface under the pointer
// when the model is enlarged, otherwise its center.
void cql_camera_begin_rotation(CQLCamera *camera, const CQLModel *model, double x, double y);
void cql_camera_rotate(CQLCamera *camera, double dx, double dy);
void cql_camera_roll(CQLCamera *camera, double radians);
void cql_camera_pan(CQLCamera *camera, double dx, double dy);
void cql_camera_zoom(CQLCamera *camera, double factor, double x, double y);

typedef struct {
    double quaternion[4];  // x y z w
    double eye[3];
    double halfHeight;  // of the visible area, in model units
    double nearPlane, farPlane;
    double radius;
    double magnification;  // about 1 when the model fits
} CQLCameraState;
void cql_camera_state(const CQLCamera *camera, CQLCameraState *state);

#ifdef __cplusplus
}
#endif
