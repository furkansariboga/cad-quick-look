#import "CQLReaderService.h"

#import <xpc/xpc.h>

#include "cad_core.h"

// The result is a connection for this file. NULL: the reader can't be started.
static void *startReader(const char *format, uint64_t maxTriangles, int input, int output) {
    NSString *name = [NSBundle.mainBundle.bundleIdentifier stringByAppendingString:@".Reader"];
    // macOS ends an idle service. It may do so just now.
    for (int attempt = 0; name && attempt < 5; ++attempt) {
        xpc_connection_t service = xpc_connection_create(name.UTF8String, nullptr);
        xpc_connection_set_event_handler(service, ^(xpc_object_t event) {});
        xpc_connection_resume(service);
        xpc_object_t message = xpc_dictionary_create(nullptr, nullptr, 0);
        xpc_dictionary_set_string(message, "format", format);
        xpc_dictionary_set_uint64(message, "maxTriangles", maxTriangles);
        xpc_dictionary_set_fd(message, "input", input);
        xpc_dictionary_set_fd(message, "output", output);
        xpc_object_t reply = xpc_connection_send_message_with_reply_sync(service, message);
        BOOL answered = xpc_get_type(reply) == XPC_TYPE_DICTIONARY;
        if (answered && xpc_dictionary_get_bool(reply, "started")) return (__bridge_retained void *)service;
        xpc_connection_cancel(service);
        if (answered || reply == XPC_ERROR_CONNECTION_INVALID) return nullptr;
        usleep(20000);
    }
    return nullptr;
}

static void stopReader(void *reader) {
    xpc_connection_t service = (__bridge_transfer xpc_connection_t)reader;
    xpc_connection_cancel(service);
}

void CQLUseReaderService(NSTimeInterval maxSeconds) {
    cql_use_reader(startReader, stopReader, maxSeconds);
}
