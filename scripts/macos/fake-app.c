// The app of watch.test.ts, in place of Linea: no window, no sound. It answers the control port as Linea's
// `state` and `window` do, with its own pid and on screen, unless FAKE_SILENT is set (an app still starting). The seam's name,
// LINEA_BACKGROUND, is in the binary, which run-app.ts looks for.
#include <arpa/inet.h>
#include <stdio.h>
#include <stdlib.h>
#include <string.h>
#include <unistd.h>

int main(void) {
    const char *port = getenv("LINEA_CONTROL_PORT");
    if (getenv("LINEA_BACKGROUND") == NULL || port == NULL) return 2;
    if (getenv("FAKE_SILENT") != NULL) for (;;) pause();
    int server = socket(AF_INET, SOCK_STREAM, 0), yes = 1;
    setsockopt(server, SOL_SOCKET, SO_REUSEADDR, &yes, sizeof yes);
    struct sockaddr_in at = {.sin_family = AF_INET, .sin_port = htons((unsigned short)atoi(port)), .sin_addr.s_addr = htonl(INADDR_LOOPBACK)};
    // A second one finds the port taken: it stays up, as any process left behind would.
    if (bind(server, (struct sockaddr *)&at, sizeof at) != 0 || listen(server, 8) != 0) for (;;) pause();
    for (;;) {
        int client = accept(server, NULL, NULL);
        if (client < 0) continue;
        char request[4096], body[64], answer[256];
        (void)read(client, request, sizeof request);
        snprintf(body, sizeof body, "{\"control\":{\"pid\":%d},\"visible\":true}", getpid());
        snprintf(answer, sizeof answer, "HTTP/1.1 200 OK\r\nContent-Type: application/json\r\nContent-Length: %zu\r\nConnection: close\r\n\r\n%s", strlen(body), body);
        (void)write(client, answer, strlen(answer));
        close(client);
    }
}
