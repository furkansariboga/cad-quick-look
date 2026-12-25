// STEP, IGES and BREP through the C interface: brep-test valid|hostile|stuck <samples>
#include "cad_core.h"

#include <atomic>
#include <chrono>
#include <cmath>
#include <cstdio>
#include <cstring>
#include <fstream>
#include <random>
#include <set>
#include <string>
#include <thread>
#include <unistd.h>

static int failures = 0;
#define CHECK(condition)                                                                       \
    do {                                                                                       \
        if (!(condition)) ++failures, std::printf("line %d: failed: %s\n", __LINE__, #condition); \
    } while (0)

static CQLStatus load(const std::string& path, CQLModel** m, std::string* message = nullptr, CQLCancelled cancelled = nullptr) {
    char error[256] = "";
    CQLStatus s = cql_model_load(path.c_str(), cancelled, nullptr, m, error, sizeof error);
    if (message) *message = error;
    return s;
}

static void checkBracket(const std::string& path, bool hasColors) {
    std::printf("%s\n", path.c_str());
    CQLModel* m = nullptr;
    std::string message;
    if (load(path, &m, &message) != CQLLoaded) {
        ++failures;
        std::printf("not loaded: %s\n", message.c_str());
        return;
    }
    CQLModelView v;
    cql_model_view(m, &v);
    // The plate, and the pins that stick out of it to the top and to the right.
    CHECK(std::fabs(v.size[0] - 110) < 0.2);
    CHECK(std::fabs(v.size[1] - 50) < 0.2);
    CHECK(std::fabs(v.size[2] - 30) < 0.2);
    CHECK(std::fabs(v.center[0] - 55) < 0.1 && std::fabs(v.center[1] - 25) < 0.1 && std::fabs(v.center[2] - 15) < 0.1);
    CHECK(std::strcmp(v.unit, "mm") == 0);
    CHECK(v.edgeCount > 100);

    double volume = 0;
    size_t wrong = 0;
    for (size_t i = 0; i < v.indexCount; i += 3) {
        const float *p[3], *n[3];
        for (int k = 0; k < 3; ++k) p[k] = v.positions + v.indices[i + k] * 3, n[k] = v.normals + v.indices[i + k] * 3;
        double u[3], w[3];
        for (int k = 0; k < 3; ++k) u[k] = p[1][k] - p[0][k], w[k] = p[2][k] - p[0][k];
        double c[3] = {u[1] * w[2] - u[2] * w[1], u[2] * w[0] - u[0] * w[2], u[0] * w[1] - u[1] * w[0]};
        volume += (c[0] * p[0][0] + c[1] * p[0][1] + c[2] * p[0][2]) / 6;
        for (int k = 0; k < 3; ++k) wrong += c[0] * n[k][0] + c[1] * n[k][1] + c[2] * n[k][2] < 0;
    }
    CHECK(wrong == 0);  // the surface normals agree with the triangles, also in the turned pin
    // Plate, boss, holes, and per pin a cylinder with a ball on its end.
    double boss = M_PI * 20 / 3 * (18 * 18 + 18 * 14 + 14 * 14), cap = std::sqrt(36.0 - 16);
    double ball = 4 / 3. * M_PI * 216 - M_PI * (6 - cap) * (6 - cap) * (18 - (6 - cap)) / 3;
    double expected = 40000 + boss - M_PI * 81 * 30 - 4 * M_PI * 16 * 10 + 2 * (M_PI * 16 * (24 - cap) + ball);
    std::printf("volume %.0f, expected %.0f, %zu triangles\n", volume, expected, v.indexCount / 3);
    CHECK(std::fabs(volume / expected - 1) < 0.01);
    if (hasColors) {
        CHECK(v.groupCount == 2);
        std::set<int> reds;
        for (size_t i = 0; i < v.groupCount; ++i) {
            CHECK(v.groups[i].hasColor);
            reds.insert(v.groups[i].rgba[0]);
        }
        CHECK(reds == (std::set<int>{64, 242}));
    }
    cql_model_free(m);
}

static bool always(void*) { return true; }

static void valid(const std::string& samples) {
    checkBracket(samples + "/bracket.step", true);
    checkBracket(samples + "/bracket.stpz", true);
    checkBracket(samples + "/bracket.igs", true);
    checkBracket(samples + "/packed.igs", true);
    checkBracket(samples + "/bracket.brep", false);
    checkBracket(samples + "/bracket-binary.brep", false);
    CQLModel* m;
    for (const char* name : {"/nested.brep", "/endless.brep", "/endless-edge.brep"}) {
        CHECK(load(samples + name, &m) == CQLLoaded);
        if (!m) continue;
        CQLModelView v;
        cql_model_view(m, &v);
        CHECK(v.indexCount == 36);
        CHECK(std::fabs(v.size[0] - 10) < 1e-4 && std::fabs(v.size[1] - 20) < 1e-4 && std::fabs(v.size[2] - 30) < 1e-4);
        CHECK(std::fabs(v.center[2] - 15) < 1e-4);
        cql_model_free(m);
    }
    CHECK(load(samples + "/bracket.step", &m, nullptr, always) == CQLCancelledByCaller);
    CHECK(m == nullptr);
    for (const char* name : {"/bracket.stl", "/bracket.3mf", "/bracket.obj"}) {
        CHECK(load(samples + name, &m) == CQLLoaded);
        cql_model_free(m);
    }
}

static void hostile(const std::string& samples) {
    const char* base = std::getenv("TMPDIR");
    std::string directory = std::string(base ? base : "/tmp") + "/cql-brep-XXXXXX";
    if (!mkdtemp(&directory[0])) std::exit(2);
    std::mt19937 random(7);
    const std::pair<const char*, int> cases[] = {{"bracket.step", 60}, {"bracket.igs", 40}, {"bracket.brep", 60}, {"bracket-binary.brep", 60}};
    for (const auto& c : cases) {
        std::ifstream in(samples + "/" + c.first, std::ios::binary);
        const std::string good((std::istreambuf_iterator<char>(in)), {});
        std::string path = directory + "/" + c.first;
        int loaded = 0;
        for (int i = 0; i < c.second; ++i) {
            std::string s = good;
            if (i % 3 == 0) s.resize(random() % s.size());
            else if (i % 3 == 1) s.erase(random() % s.size(), 1 + random() % 200);
            else
                for (int n = 1 + int(random() % 10); n-- > 0;) s[random() % s.size()] = "0123456789#(),-.$*"[random() % 18];
            std::ofstream(path, std::ios::binary) << s;
            std::printf("%s %d\n", c.first, i);
            std::fflush(stdout);  // says which one it was, after a crash
            CQLModel* m = nullptr;
            if (load(path, &m) == CQLLoaded) ++loaded;
            cql_model_free(m);
        }
        std::printf("%s: %d of %d still loaded\n", c.first, loaded, c.second);
        unlink(path.c_str());
    }
    for (const char* name : {"/a.step", "/a.igs", "/a.brep"}) {
        for (const std::string& s : {std::string("hello"), std::string(5000, '\0'), std::string("ISO-10303-21;")}) {
            std::ofstream(directory + name, std::ios::binary) << s;
            CQLModel* m = nullptr;
            std::string message;
            CHECK(load(directory + name, &m, &message) == CQLFailed && !message.empty());
        }
        unlink((directory + name).c_str());
    }
    rmdir(directory.c_str());
}

// A file that Open CASCADE never finishes must not get in the way of others.
static void stuck(const std::string& samples) {
    using Clock = std::chrono::steady_clock;
    auto seconds = [](Clock::time_point since) { return std::chrono::duration<double>(Clock::now() - since).count(); };
    std::ifstream in(samples + "/bracket.step", std::ios::binary);
    std::string s((std::istreambuf_iterator<char>(in)), {});
    for (const char* damage : {"(#745,#774,#795,#796)\0(#745,#774,#795,#7i6)", "('',#925,1.)\0('',#925\v1.)"}) {
        size_t at = s.find(damage), length = std::strlen(damage);
        CHECK(at != std::string::npos);
        if (at != std::string::npos) s.replace(at, length, damage + length + 1);
    }
    std::string path = samples + "/stuck.step";
    std::ofstream(path, std::ios::binary) << s;

    // Without a cancel it ends with a message.
    Clock::time_point start = Clock::now();
    std::thread patient([&] {
        CQLModel* m = nullptr;
        std::string message;
        CHECK(load(path, &m, &message) == CQLFailed);
        std::printf("given up after %.1f s: %s\n", seconds(start), message.c_str());
        CHECK(message.find("too long") != std::string::npos && seconds(start) > 25 && seconds(start) < 45);
    });
    static std::atomic<bool> stop{false};
    std::atomic<double> returned{0};
    std::thread impatient([&] {
        CQLModel* m = nullptr;
        CHECK(load(path, &m, nullptr, [](void*) { return stop.load(); }) == CQLCancelledByCaller);
        returned = seconds(start);
    });
    std::this_thread::sleep_for(std::chrono::seconds(2));
    CHECK(returned == 0);  // or the file is not stuck
    Clock::time_point next = Clock::now();
    CQLModel* m = nullptr;
    CHECK(load(samples + "/bracket.step", &m) == CQLLoaded);
    cql_model_free(m);
    std::printf("the next file took %.2f s\n", seconds(next));
    CHECK(seconds(next) < 5);
    stop = true;
    double stopped = seconds(start);
    impatient.join();
    CHECK(returned - stopped < 1);
    patient.join();
}

int main(int argc, char** argv) {
    if (argc != 3) return 64;
    if (std::string(argv[1]) == "valid") valid(argv[2]);
    else if (std::string(argv[1]) == "stuck") stuck(argv[2]);
    else hostile(argv[2]);
    std::printf(failures ? "%d checks failed\n" : "all checks passed\n", failures);
    return failures != 0;
}
