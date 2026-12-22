#include <stdbool.h>
#include <Network/Network.h>
#include <dispatch/dispatch.h>

extern void icebreak_network_cost(bool restricted);

// One monitor for the lifetime of the app, shared across account switches.
void icebreak_monitor_network(void) {
    static nw_path_monitor_t monitor;
    monitor = nw_path_monitor_create();
    nw_path_monitor_set_queue(monitor, dispatch_get_global_queue(QOS_CLASS_UTILITY, 0));
    nw_path_monitor_set_update_handler(monitor, ^(nw_path_t path) {
        bool limited = nw_path_get_status(path) != nw_path_status_satisfied ||
                       nw_path_is_expensive(path);
        if (__builtin_available(iOS 13, macOS 10.15, *)) {
            limited |= nw_path_is_constrained(path);
        }
        icebreak_network_cost(limited);
    });
    nw_path_monitor_start(monitor);
}
