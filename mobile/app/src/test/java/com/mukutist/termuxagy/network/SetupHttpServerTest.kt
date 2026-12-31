package com.mukutist.termuxagy.network

import org.junit.Assert.assertArrayEquals
import org.junit.Assert.assertFalse
import org.junit.Assert.assertTrue
import org.junit.Test
import java.io.ByteArrayInputStream
import java.net.HttpURLConnection
import java.net.Socket
import java.net.URL

class SetupHttpServerTest {

    @Test
    fun `serves install script and binary over loopback with valid OTP secret and rejects missing secret`() {
        val dummyBin = ByteArray(256) { (it % 251).toByte() }
        val secret = "9f86d081884c7d659a2feaa0c55ad015a3bf4f1b2b0b822cd15d6c15b0f00a08"
        val srv = SetupHttpServer(
            assetLoader = { ByteArrayInputStream(dummyBin) },
            token = secret,
            preferredPort = 0,
            bridgePort = 49220
        )
        val port = srv.start()
        try {
            // 1. Missing or wrong OTP secret is rejected with 403 and NEVER reveals pairing token.
            val noSecretConn = URL("http://127.0.0.1:$port/install.sh").openConnection() as HttpURLConnection
            assertEqualsCompat(403, noSecretConn.responseCode)

            val wrongSecretConn = URL("http://127.0.0.1:$port/bridge?s=0000000000000000").openConnection() as HttpURLConnection
            assertEqualsCompat(403, wrongSecretConn.responseCode)

            // 2. Valid ?s=<otp> serves install script containing OTP-protected /bridge URL + external-apps config.
            val otp = srv.setupSecret
            val scriptConn = URL("http://127.0.0.1:$port/install.sh?s=$otp").openConnection() as HttpURLConnection
            assertEqualsCompat(200, scriptConn.responseCode)
            val script = scriptConn.inputStream.bufferedReader().readText()
            assertTrue(script.contains("allow-external-apps = true"))
            assertTrue(script.contains(".termux-agy/token"))
            assertTrue(script.contains("127.0.0.1:$port/bridge?s=$otp"))
            assertTrue(script.contains("umask 077"))
            assertTrue(script.contains("bridge.pid"))
            val curStopIdx = script.indexOf("CUR_PID")
            val startCallIdx = script.lastIndexOf("sh \"\$DIR/start.sh\"")
            assertTrue("Expected CUR_PID restart before start.sh", curStopIdx in 0 until startCallIdx)
            assertFalse(script.contains("set -x"))

            val binConn = URL("http://127.0.0.1:$port/bridge?s=$otp").openConnection() as HttpURLConnection
            assertEqualsCompat(200, binConn.responseCode)
            val gotBytes = binConn.inputStream.readBytes()
            assertArrayEquals(dummyBin, gotBytes)
        } finally {
            srv.stop()
        }
    }

    @Test
    fun `rejects DNS rebinding host header with 403 and rejects unsafe non-hex tokens`() {
        val secret = "9f86d081884c7d659a2feaa0c55ad015a3bf4f1b2b0b822cd15d6c15b0f00a08"
        val srv = SetupHttpServer(
            assetLoader = { ByteArrayInputStream(byteArrayOf(1, 2, 3)) },
            token = secret,
            preferredPort = 0,
            bridgePort = 49220
        )
        val port = srv.start()
        try {
            Socket("127.0.0.1", port).use { sock ->
                val req = "GET /install.sh?s=${srv.setupSecret} HTTP/1.1\r\nHost: evil.example:$port\r\nConnection: close\r\n\r\n"
                sock.getOutputStream().write(req.toByteArray(Charsets.US_ASCII))
                sock.getOutputStream().flush()
                val rawResp = sock.getInputStream().bufferedReader().readText()
                assertTrue("Expected 403 Forbidden but got:\n$rawResp", rawResp.startsWith("HTTP/1.1 403"))
                assertFalse(rawResp.contains(secret))
            }

            var rejectedUnsafeToken = false
            try {
                srv.buildInstallScript(port, "bad\"; touch /tmp/pwn; #", 49220)
            } catch (_: IllegalArgumentException) {
                rejectedUnsafeToken = true
            }
            assertTrue("Expected IllegalArgumentException for non-hex token", rejectedUnsafeToken)
        } finally {
            srv.stop()
        }
    }

    private fun assertEqualsCompat(expected: Int, actual: Int) {
        if (expected != actual) {
            throw AssertionError("Expected $expected but was $actual")
        }
    }
}
