/* Hosts a port, or joins a host when a code is given. Also valid as C++.
 *
 *   example            host port 25565/tcp and print the code
 *   example <code>     join a host and print the address to use
 */
#include <stdio.h>

#ifdef _WIN32
#include <windows.h>
#define pause_ms(ms) Sleep(ms)
#else
#include <unistd.h>
#define pause_ms(ms) usleep((ms) * 1000)
#endif

#include "tunnel_connect.h"

static int fail(tc_instance *tc, const char *what)
{
    char *error = tc_last_error();
    fprintf(stderr, "%s: %s\n", what, error ? error : "unknown error");
    tc_free_string(error);
    tc_close(tc);
    return 1;
}

int main(int argc, char **argv)
{
    const char *code = argc > 1 ? argv[1] : NULL;
    int wanted = code ? TC_STATE_CONNECTED : TC_STATE_READY;
    uint64_t tunnel = 0;
    int state = TC_STATE_STARTING;
    int i;
    char *text;

    printf("Tunnel-Connect %s\n", tc_version());
    tc_instance *tc = tc_open(code ? "tc-data/guest" : "tc-data/host");
    if (!tc)
        return fail(tc, "open");

    if (code) {
        if (tc_join(tc, code, &tunnel) != TC_OK)
            return fail(tc, "join");
    } else {
        if (tc_save_profile(tc, "Example", "25565/tcp") != TC_OK)
            return fail(tc, "profile");
        if (tc_host(tc, "Example", &tunnel) != TC_OK)
            return fail(tc, "host");
    }

    for (i = 0; i < 300 && state != wanted && state != TC_STATE_FAILED; i++) {
        pause_ms(100);
        state = tc_tunnel_state(tc, tunnel);
    }
    if (state != wanted) {
        text = tc_status(tc);
        fprintf(stderr, "not ready: %s\n", text ? text : "");
        tc_free_string(text);
        tc_close(tc);
        return 1;
    }

    text = code ? tc_address(tc, tunnel) : tc_code(tc, tunnel);
    printf("%s: %s\n", code ? "Connect to" : "Code", text);
    tc_free_string(text);

    text = tc_status(tc);
    printf("%s\nPress Enter to stop.\n", text);
    tc_free_string(text);
    fflush(stdout);
    getchar();

    tc_close(tc);
    return 0;
}
