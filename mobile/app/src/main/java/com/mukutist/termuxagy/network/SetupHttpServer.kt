package com.mukutist.termuxagy.network

import java.io.BufferedInputStream
import java.io.InputStream
import java.net.InetAddress
import java.net.ServerSocket
import java.net.Socket
import java.net.SocketException
import java.security.MessageDigest
import java.security.SecureRandom
import java.util.concurrent.ArrayBlockingQueue
import java.util.concurrent.ExecutorService
import java.util.concurrent.RejectedExecutionException
import java.util.concurrent.ThreadPoolExecutor
import java.util.concurrent.TimeUnit
import java.util.concurrent.atomic.AtomicBoolean
import kotlin.concurrent.thread

class SetupHttpServer(
    private val assetLoader: () -> InputStream,
    token: String,
    private val preferredPort: Int = 49219,
    private val bridgePort: Int = 49220,
    setupSecretOverride: String? = null
) {
    private val token: String = token.trim().also {
        require(TOKEN_HEX_REGEX.matches(it)) {
            "Pairing token must be hexadecimal (32-128 chars)"
        }
    }
    val setupSecret: String = (setupSecretOverride?.trim()?.takeIf { it.isNotEmpty() } ?: generateSetupSecret()).also {
        require(OTP_HEX_REGEX.matches(it)) {
            "Setup secret must be hexadecimal (16-64 chars)"
        }
    }

    @Volatile
    private var serverSocket: ServerSocket? = null
    private val running = AtomicBoolean(false)
    private var acceptThread: Thread? = null
    private var workers: ExecutorService? = null

    val actualPort: Int
        get() = serverSocket?.localPort ?: 0

    @Synchronized
    fun start(): Int {
        if (running.get() && serverSocket != null) {
            return actualPort
        }
        val loopback = InetAddress.getByName("127.0.0.1")
        val bound = bindLoopbackSocket(loopback, preferredPort)
        val boundPort = bound.localPort
        serverSocket = bound
        running.set(true)
        val pool = ThreadPoolExecutor(
            2,
            4,
            10L,
            TimeUnit.SECONDS,
            ArrayBlockingQueue(16),
            ThreadPoolExecutor.AbortPolicy()
        )
        workers = pool
        acceptThread = thread(isDaemon = true, name = "termuxagy-setup-http") {
            while (running.get()) {
                val client = try {
                    bound.accept()
                } catch (_: SocketException) {
                    break
                } catch (_: Throwable) {
                    if (!running.get()) break else continue
                }
                try {
                    pool.execute { handleClient(client, boundPort) }
                } catch (_: RejectedExecutionException) {
                    runCatching { client.close() }
                }
            }
        }
        return boundPort
    }

    @Synchronized
    fun stop() {
        running.set(false)
        runCatching { serverSocket?.close() }
        serverSocket = null
        workers?.shutdownNow()
        workers = null
        acceptThread = null
    }

    private fun bindLoopbackSocket(loopback: InetAddress, preferred: Int): ServerSocket {
        if (preferred > 0) {
            runCatching {
                return ServerSocket().apply {
                    reuseAddress = true
                    bind(java.net.InetSocketAddress(loopback, preferred), 16)
                }
            }
        }
        return ServerSocket().apply {
            reuseAddress = true
            bind(java.net.InetSocketAddress(loopback, 0), 16)
        }
    }

    private data class ParsedHttpRequest(
        val method: String,
        val target: String,
        val hostHeader: String?
    )

    private fun handleClient(socket: Socket, boundPort: Int) {
        socket.use { sock ->
            sock.soTimeout = 2000
            val input = BufferedInputStream(sock.getInputStream())
            val parsed = readRequestBounded(input, maxBytes = 8192) ?: return
            if (!isValidLoopbackHost(parsed.hostHeader, boundPort)) {
                writeTextResponse(sock, 403, "Forbidden", "text/plain", "Forbidden host\n")
                return
            }
            if (parsed.method != "GET") {
                writeTextResponse(sock, 405, "Method Not Allowed", "text/plain", "Method not allowed\n")
                return
            }
            val rawPath = parsed.target.substringBefore('?')
            val rawQuery = parsed.target.substringAfter('?', "")
            if (!isValidSetupQuerySecret(rawQuery)) {
                writeTextResponse(sock, 403, "Forbidden", "text/plain", "Invalid or missing pairing secret\n")
                return
            }
            when (rawPath) {
                "/install.sh" -> {
                    val script = buildInstallScript(boundPort, token, bridgePort)
                    writeTextResponse(sock, 200, "OK", "text/x-shellscript; charset=utf-8", script)
                }
                "/bridge" -> {
                    val bytes = assetLoader().use { it.readBytes() }
                    writeBinaryResponse(sock, bytes)
                }
                else -> {
                    writeTextResponse(sock, 404, "Not Found", "text/plain", "Not found\n")
                }
            }
        }
    }

    private fun isValidSetupQuerySecret(rawQuery: String): Boolean {
        if (rawQuery.isBlank()) return false
        val provided = rawQuery.split('&')
            .firstNotNullOfOrNull { pair ->
                val eq = pair.indexOf('=')
                if (eq > 0 && pair.substring(0, eq) == "s") pair.substring(eq + 1) else null
            } ?: return false
        return MessageDigest.isEqual(
            provided.toByteArray(Charsets.UTF_8),
            setupSecret.toByteArray(Charsets.UTF_8)
        )
    }

    private fun readRequestBounded(input: BufferedInputStream, maxBytes: Int): ParsedHttpRequest? {
        val lineBuf = StringBuilder()
        var firstLine: String? = null
        var hostHeader: String? = null
        var total = 0
        var emptyLineSeen = false
        while (total < maxBytes) {
            val b = input.read()
            if (b == -1) break
            total++
            if (b == '\r'.code) continue
            if (b == '\n'.code) {
                val line = lineBuf.toString()
                lineBuf.clear()
                if (firstLine == null) {
                    firstLine = line
                } else if (line.isEmpty()) {
                    emptyLineSeen = true
                    break
                } else {
                    val colonIdx = line.indexOf(':')
                    if (colonIdx > 0 && line.substring(0, colonIdx).equals("host", ignoreCase = true)) {
                        hostHeader = line.substring(colonIdx + 1).trim()
                    }
                }
            } else {
                lineBuf.append(b.toChar())
            }
        }
        val reqLine = firstLine?.takeIf { emptyLineSeen || it.isNotBlank() } ?: return null
        val parts = reqLine.split(' ')
        if (parts.size < 2) return null
        return ParsedHttpRequest(method = parts[0], target = parts[1], hostHeader = hostHeader)
    }

    private fun isValidLoopbackHost(hostHeader: String?, port: Int): Boolean {
        val h = hostHeader?.trim()?.lowercase() ?: return false
        return h == "127.0.0.1" ||
            h == "127.0.0.1:$port" ||
            h == "localhost" ||
            h == "localhost:$port" ||
            h == "[::1]" ||
            h == "[::1]:$port" ||
            h == "::1"
    }

    private fun writeTextResponse(
        sock: Socket,
        code: Int,
        reason: String,
        contentType: String,
        body: String
    ) {
        val bodyBytes = body.toByteArray(Charsets.UTF_8)
        val headers = "HTTP/1.1 $code $reason\r\n" +
            "Content-Type: $contentType\r\n" +
            "Content-Length: ${bodyBytes.size}\r\n" +
            "Cache-Control: no-store\r\n" +
            "Connection: close\r\n\r\n"
        val out = sock.getOutputStream()
        out.write(headers.toByteArray(Charsets.US_ASCII))
        out.write(bodyBytes)
        out.flush()
    }

    private fun writeBinaryResponse(sock: Socket, bytes: ByteArray) {
        val headers = "HTTP/1.1 200 OK\r\n" +
            "Content-Type: application/octet-stream\r\n" +
            "Content-Length: ${bytes.size}\r\n" +
            "Cache-Control: no-store\r\n" +
            "Connection: close\r\n\r\n"
        val out = sock.getOutputStream()
        out.write(headers.toByteArray(Charsets.US_ASCII))
        out.write(bytes)
        out.flush()
    }

    fun buildInstallScript(
        setupPort: Int,
        authToken: String,
        targetBridgePort: Int = bridgePort
    ): String {
        val safeToken = authToken.trim()
        require(TOKEN_HEX_REGEX.matches(safeToken)) {
            "Pairing token must be hexadecimal (32-128 chars)"
        }
        return """#!/usr/bin/env sh
set -eu
umask 077

if [ -z "${'$'}{HOME:-}" ] || [ ! -d "${'$'}HOME" ]; then
  echo "[ERR] HOME not set. Run this inside Termux." >&2
  exit 1
fi

if ! command -v agy >/dev/null 2>&1; then
  echo "[ERR] 'agy' command not found in Termux PATH. Install agy first." >&2
  exit 1
fi

DIR="${'$'}HOME/.termux-agy"
mkdir -p "${'$'}DIR" "${'$'}HOME/.termux"

printf '%s\n' '$safeToken' > "${'$'}HOME/.termux-agy/token"
chmod 600 "${'$'}HOME/.termux-agy/token"

curl -fsSL "http://127.0.0.1:$setupPort/bridge?s=$setupSecret" -o "${'$'}DIR/termux-agy-bridge.tmp"
chmod 700 "${'$'}DIR/termux-agy-bridge.tmp"
mv -f "${'$'}DIR/termux-agy-bridge.tmp" "${'$'}DIR/termux-agy-bridge"

PROPS="${'$'}HOME/.termux/termux.properties"
touch "${'$'}PROPS"
if ! grep -qE '^[[:space:]]*allow-external-apps[[:space:]]*=[[:space:]]*true' "${'$'}PROPS"; then
  printf '\nallow-external-apps = true\n' >> "${'$'}PROPS"
fi
termux-reload-settings >/dev/null 2>&1 || true

cat > "${'$'}DIR/start.sh" <<'EOF_START'
#!/usr/bin/env sh
set -eu
export PREFIX="${'$'}{PREFIX:-/data/data/com.termux/files/usr}"
export PATH="${'$'}PREFIX/bin:${'$'}PATH"
DIR="${'$'}HOME/.termux-agy"
PID_FILE="${'$'}DIR/bridge.pid"
LOG_FILE="${'$'}DIR/bridge.log"

if [ -f "${'$'}PID_FILE" ]; then
  OLD_PID="${'$'}(cat "${'$'}PID_FILE" 2>/dev/null || true)"
  if [ -n "${'$'}OLD_PID" ] && kill -0 "${'$'}OLD_PID" 2>/dev/null; then
    if curl -fsS -m 1 "http://127.0.0.1:$targetBridgePort/health" >/dev/null 2>&1; then
      echo "[OK] termux-agy-bridge already running (PID ${'$'}OLD_PID)"
      exit 0
    fi
    kill "${'$'}OLD_PID" 2>/dev/null || true
    sleep 0.3
  fi
fi

command -v termux-wake-lock >/dev/null 2>&1 && termux-wake-lock >/dev/null 2>&1 || true
nohup "${'$'}DIR/termux-agy-bridge" \
  --bind "127.0.0.1:$targetBridgePort" \
  --token-file "${'$'}DIR/token" \
  --pid-file "${'$'}PID_FILE" \
  --agy-bin "${'$'}(command -v agy)" \
  >"${'$'}LOG_FILE" 2>&1 </dev/null &
sleep 0.5
curl -fsS -m 2 "http://127.0.0.1:$targetBridgePort/health" >/dev/null 2>&1 || true
echo "[OK] termux-agy-bridge started on 127.0.0.1:$targetBridgePort"
EOF_START
chmod 700 "${'$'}DIR/start.sh"

if [ -f "${'$'}DIR/bridge.pid" ]; then
  CUR_PID="${'$'}(cat "${'$'}DIR/bridge.pid" 2>/dev/null || true)"
  if [ -n "${'$'}CUR_PID" ] && kill -0 "${'$'}CUR_PID" 2>/dev/null; then
    kill "${'$'}CUR_PID" 2>/dev/null || true
    sleep 0.4
  fi
fi

sh "${'$'}DIR/start.sh"
echo "[OK] Setup complete. Switch back to RustGravity Mobile."
"""
    }

    companion object {
        private val TOKEN_HEX_REGEX = Regex("^[0-9a-fA-F]{32,128}$")
        private val OTP_HEX_REGEX = Regex("^[0-9a-fA-F]{16,64}$")

        private fun generateSetupSecret(): String {
            val bytes = ByteArray(16)
            SecureRandom().nextBytes(bytes)
            return bytes.joinToString("") { "%02x".format(it) }
        }
    }
}
