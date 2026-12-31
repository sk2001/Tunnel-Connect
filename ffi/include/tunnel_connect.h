/* Tunnel-Connect as a native library.
 *
 * Documentation: README.md of the library archive (docs/library.md in the
 * repository).
 *
 * - All text is UTF-8, zero terminated.
 * - Every `char *` returned by the library must be released with tc_free_string,
 *   never with free() or delete.
 * - Functions returning int give TC_OK or TC_ERROR, unless stated otherwise.
 *   After a failure (TC_ERROR or NULL), tc_last_error() on the same thread
 *   tells why.
 * - An instance can be used from several threads, except that tc_close must be
 *   the last call.
 * - Do not call the library from a DllMain or a static destructor.
 */
#ifndef TUNNEL_CONNECT_H
#define TUNNEL_CONNECT_H

#include <stdint.h>

#ifdef __cplusplus
extern "C" {
#endif

#define TC_OK 0
#define TC_ERROR (-1)

/* Values of tc_tunnel_state. */
#define TC_STATE_STARTING 0
#define TC_STATE_READY 1 /* host ready to be joined */
#define TC_STATE_CONNECTING 2
#define TC_STATE_CONNECTED 3 /* guest connected */
#define TC_STATE_RECONNECTING 4
#define TC_STATE_KICKED 5
#define TC_STATE_BANNED 6
#define TC_STATE_FAILED 7

typedef struct tc_instance tc_instance;

/* Library version. Do not free. */
const char *tc_version(void);

/* Reason of the last failure on this thread. Free with tc_free_string. */
char *tc_last_error(void);

void tc_free_string(char *text);

/* `folder` keeps the profiles, keys and log of your application. It is created
 * if needed and can be used by one instance at a time. NULL on failure. */
tc_instance *tc_open(const char *folder);

/* Stops the tunnels, warns the other side (up to 3 seconds) and frees. */
void tc_close(tc_instance *instance);

/* Name of this PC, shown to hosts. */
int tc_set_machine_name(tc_instance *instance, const char *name);

/* Your own relay server, such as "https://relay.example.com". NULL or "" for
 * the public iroh relays. Applies to tunnels hosted afterwards; for joined
 * tunnels, set it before the first tc_join of the instance. */
int tc_set_relay(tc_instance *instance, const char *url);

/* Creates or updates a profile to host. `ports` is a comma separated list such
 * as "25565/tcp,19132/udp". */
int tc_save_profile(tc_instance *instance, const char *name, const char *ports);

/* Hosts a saved profile. `tunnel` receives its number, and may be NULL. */
int tc_host(tc_instance *instance, const char *profile, uint64_t *tunnel);

/* Joins a host with its code. */
int tc_join(tc_instance *instance, const char *code, uint64_t *tunnel);

/* A TC_STATE_* value, or TC_ERROR. */
int tc_tunnel_state(tc_instance *instance, uint64_t tunnel);

/* Code of a tunnel; NULL while there is none. Free with tc_free_string. */
char *tc_code(tc_instance *instance, uint64_t tunnel);

/* Guest: local address to connect to; NULL until connected. */
char *tc_address(tc_instance *instance, uint64_t tunnel);

/* All tunnels as JSON (see README.md). Free with tc_free_string. */
char *tc_status(tc_instance *instance);

/* A command as JSON, for example {"command":"kick","tunnel":1,"machine":"..."}.
 * See README.md for the list. */
int tc_command(tc_instance *instance, const char *json);

#ifdef __cplusplus
}
#endif

#endif /* TUNNEL_CONNECT_H */
