(() => {
    const protocol = location.protocol === "https:" ? "wss:" : "ws:";
    const url = `${protocol}//${location.host}/_ws`;
    let reconnecting = false;

    const showError = (message) => {
        let overlay = document.getElementById("statisk-error");
        if (!overlay) {
            overlay = document.createElement("pre");
            overlay.id = "statisk-error";
            overlay.style.cssText = [
                "position: fixed",
                "inset: 0",
                "z-index: 2147483647",
                "margin: 0",
                "padding: 2rem",
                "overflow: auto",
                "background: rgba(20, 20, 20, 0.95)",
                "color: #ff8080",
                "font: 14px/1.5 ui-monospace, monospace",
                "white-space: pre-wrap",
            ].join(";");
            document.body.appendChild(overlay);
        }
        overlay.textContent = `Build failed\n\n${message}`;
    };

    const connect = () => {
        const socket = new WebSocket(url);

        socket.addEventListener("open", () => {
            if (reconnecting) {
                window.location.reload();
            }
        });

        socket.addEventListener("message", (event) => {
            const message = JSON.parse(event.data);
            switch (message.type) {
                case "reload":
                    window.location.reload();
                    break;
                case "error":
                    showError(message.message);
                    break;
                default:
                    console.error(`Unknown websocket message: ${event.data}`);
            }
        });

        socket.addEventListener("close", () => {
            reconnecting = true;
            setTimeout(connect, 2000);
        });

        socket.addEventListener("error", () => {
            socket.close();
        });
    };

    connect();
})();
