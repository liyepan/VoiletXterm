package com.linuxacme.voiletxterm.storage

import kotlinx.serialization.encodeToString
import kotlinx.serialization.json.Json
import java.nio.charset.StandardCharsets
import java.nio.file.Files
import java.nio.file.Path
import java.nio.file.attribute.PosixFilePermissions
import java.security.MessageDigest
import java.security.SecureRandom
import java.util.Base64
import javax.crypto.Cipher
import javax.crypto.spec.GCMParameterSpec
import javax.crypto.spec.SecretKeySpec

/**
 * Stores SSH passwords outside sessions.json:
 * - Linux: prefers secret-tool (GNOME Keyring / KWallet Secret Service), falls back to 0600 AES-256-GCM vault.
 * - Windows: uses PowerShell DPAPI (ProtectedData CurrentUser) stored in %APPDATA%\VoiletXterm\.vault.dpapi, falls back to AES-256-GCM vault.
 * - macOS: uses security find/add-generic-password, falls back to 0600 AES-256-GCM vault.
 */
class CredentialStore(
    private val configDir: Path = ConfigStore.defaultConfigDir()
) {
    private val os = System.getProperty("os.name").lowercase()
    private val json = Json { ignoreUnknownKeys = true }
    private val vaultFile: Path get() = configDir.resolve(".vault.dat")

    fun savePassword(sessionId: String, password: String) {
        if (password.isEmpty()) {
            deletePassword(sessionId)
            return
        }
        val storedInOs = when {
            os.contains("linux") -> saveLinuxSecretTool(sessionId, password)
            os.contains("mac") -> saveMacKeychain(sessionId, password)
            os.contains("win") -> saveWindowsDpapi(sessionId, password)
            else -> false
        }
        if (!storedInOs) {
            saveFallbackVault(sessionId, password)
        }
    }

    fun loadPassword(sessionId: String): String? {
        val fromOs = when {
            os.contains("linux") -> loadLinuxSecretTool(sessionId)
            os.contains("mac") -> loadMacKeychain(sessionId)
            os.contains("win") -> loadWindowsDpapi(sessionId)
            else -> null
        }
        if (fromOs != null) return fromOs
        return loadFallbackVault(sessionId)
    }

    fun deletePassword(sessionId: String) {
        when {
            os.contains("linux") -> deleteLinuxSecretTool(sessionId)
            os.contains("mac") -> deleteMacKeychain(sessionId)
            os.contains("win") -> deleteWindowsDpapi(sessionId)
        }
        deleteFallbackVault(sessionId)
    }

    // --- Linux secret-tool ---
    private fun saveLinuxSecretTool(sessionId: String, password: String): Boolean {
        return try {
            val pb = ProcessBuilder(
                "secret-tool", "store",
                "--label=VoiletXterm SSH (${sessionId})",
                "service", SERVICE_NAME,
                "account", sessionId
            )
            val proc = pb.start()
            proc.outputStream.use { it.write(password.toByteArray(StandardCharsets.UTF_8)) }
            proc.waitFor() == 0
        } catch (_: Exception) {
            false
        }
    }

    private fun loadLinuxSecretTool(sessionId: String): String? {
        return try {
            val pb = ProcessBuilder(
                "secret-tool", "lookup",
                "service", SERVICE_NAME,
                "account", sessionId
            )
            val proc = pb.start()
            val out = proc.inputStream.bufferedReader(StandardCharsets.UTF_8).readText()
            if (proc.waitFor() == 0 && out.isNotEmpty()) out.trimEnd('\r', '\n') else null
        } catch (_: Exception) {
            null
        }
    }

    private fun deleteLinuxSecretTool(sessionId: String) {
        try {
            ProcessBuilder("secret-tool", "clear", "service", SERVICE_NAME, "account", sessionId)
                .start()
                .waitFor()
        } catch (_: Exception) {
        }
    }

    // --- macOS security ---
    private fun saveMacKeychain(sessionId: String, password: String): Boolean {
        return try {
            val proc = ProcessBuilder(
                "security", "add-generic-password", "-U",
                "-s", SERVICE_NAME, "-a", sessionId, "-w", password
            ).start()
            proc.waitFor() == 0
        } catch (_: Exception) {
            false
        }
    }

    private fun loadMacKeychain(sessionId: String): String? {
        return try {
            val proc = ProcessBuilder(
                "security", "find-generic-password",
                "-s", SERVICE_NAME, "-a", sessionId, "-w"
            ).start()
            val out = proc.inputStream.bufferedReader(StandardCharsets.UTF_8).readText()
            if (proc.waitFor() == 0 && out.isNotEmpty()) out.trimEnd('\r', '\n') else null
        } catch (_: Exception) {
            null
        }
    }

    private fun deleteMacKeychain(sessionId: String) {
        try {
            ProcessBuilder("security", "delete-generic-password", "-s", SERVICE_NAME, "-a", sessionId)
                .start()
                .waitFor()
        } catch (_: Exception) {
        }
    }

    // --- Windows DPAPI ---
    private fun dpapiFile(sessionId: String): Path {
        val safe = sessionId.replace(Regex("[^a-zA-Z0-9._-]"), "_")
        return configDir.resolve("dpapi").resolve("$safe.bin")
    }

    private fun saveWindowsDpapi(sessionId: String, password: String): Boolean {
        return try {
            val file = dpapiFile(sessionId)
            Files.createDirectories(file.parent)
            val b64In = Base64.getEncoder().encodeToString(password.toByteArray(StandardCharsets.UTF_8))
            val escapedPath = file.toAbsolutePath().toString().replace("'", "''")
            val script = listOf(
                "Add-Type -AssemblyName System.Security",
                "\$bytes = [Convert]::FromBase64String([Console]::In.ReadToEnd().Trim())",
                "\$enc = [Security.Cryptography.ProtectedData]::Protect(\$bytes, \$null, [Security.Cryptography.DataProtectionScope]::CurrentUser)",
                "[IO.File]::WriteAllBytes('$escapedPath', \$enc)"
            ).joinToString("\n")
            val proc = ProcessBuilder("powershell", "-NoProfile", "-NonInteractive", "-Command", script).start()
            proc.outputStream.use { it.write(b64In.toByteArray(StandardCharsets.UTF_8)) }
            proc.waitFor() == 0
        } catch (_: Exception) {
            false
        }
    }

    private fun loadWindowsDpapi(sessionId: String): String? {
        return try {
            val file = dpapiFile(sessionId)
            if (!Files.exists(file)) return null
            val escapedPath = file.toAbsolutePath().toString().replace("'", "''")
            val script = listOf(
                "Add-Type -AssemblyName System.Security",
                "\$enc = [IO.File]::ReadAllBytes('$escapedPath')",
                "\$dec = [Security.Cryptography.ProtectedData]::Unprotect(\$enc, \$null, [Security.Cryptography.DataProtectionScope]::CurrentUser)",
                "[Convert]::ToBase64String(\$dec)"
            ).joinToString("\n")
            val proc = ProcessBuilder("powershell", "-NoProfile", "-NonInteractive", "-Command", script).start()
            val out = proc.inputStream.bufferedReader(StandardCharsets.UTF_8).readText().trim()
            if (proc.waitFor() == 0 && out.isNotEmpty()) {
                String(Base64.getDecoder().decode(out), StandardCharsets.UTF_8)
            } else {
                null
            }
        } catch (_: Exception) {
            null
        }
    }

    private fun deleteWindowsDpapi(sessionId: String) {
        try {
            Files.deleteIfExists(dpapiFile(sessionId))
        } catch (_: Exception) {
        }
    }

    // --- 0600 AES-256-GCM local vault fallback ---
    private fun deriveKey(): SecretKeySpec {
        val material = listOf(
            "VoiletXterm-Vault-v2",
            System.getProperty("user.name") ?: "user",
            System.getProperty("user.home") ?: "home",
            configDir.toAbsolutePath().toString()
        ).joinToString("|")
        val hash = MessageDigest.getInstance("SHA-256").digest(material.toByteArray(StandardCharsets.UTF_8))
        return SecretKeySpec(hash, "AES")
    }

    private fun readVaultMap(): MutableMap<String, String> {
        if (!Files.exists(vaultFile)) return mutableMapOf()
        return try {
            val raw = Files.readAllBytes(vaultFile)
            if (raw.size <= 12) return mutableMapOf()
            val iv = raw.copyOfRange(0, 12)
            val cipherText = raw.copyOfRange(12, raw.size)
            val cipher = Cipher.getInstance("AES/GCM/NoPadding")
            cipher.init(Cipher.DECRYPT_MODE, deriveKey(), GCMParameterSpec(128, iv))
            val plain = String(cipher.doFinal(cipherText), StandardCharsets.UTF_8)
            json.decodeFromString<Map<String, String>>(plain).toMutableMap()
        } catch (_: Exception) {
            mutableMapOf()
        }
    }

    private fun writeVaultMap(map: Map<String, String>) {
        Files.createDirectories(configDir)
        val plain = json.encodeToString(map).toByteArray(StandardCharsets.UTF_8)
        val iv = ByteArray(12).also { SecureRandom().nextBytes(it) }
        val cipher = Cipher.getInstance("AES/GCM/NoPadding")
        cipher.init(Cipher.ENCRYPT_MODE, deriveKey(), GCMParameterSpec(128, iv))
        val enc = cipher.doFinal(plain)
        val out = ByteArray(iv.size + enc.size)
        System.arraycopy(iv, 0, out, 0, iv.size)
        System.arraycopy(enc, 0, out, iv.size, enc.size)
        Files.write(vaultFile, out)
        try {
            Files.setPosixFilePermissions(vaultFile, PosixFilePermissions.fromString("rw-------"))
        } catch (_: Exception) {
            // Windows / non-POSIX filesystem
        }
    }

    private fun saveFallbackVault(sessionId: String, password: String) {
        val map = readVaultMap()
        map[sessionId] = password
        writeVaultMap(map)
    }

    private fun loadFallbackVault(sessionId: String): String? = readVaultMap()[sessionId]

    private fun deleteFallbackVault(sessionId: String) {
        if (!Files.exists(vaultFile)) return
        val map = readVaultMap()
        if (map.remove(sessionId) != null) {
            writeVaultMap(map)
        }
    }

    companion object {
        const val SERVICE_NAME = "com.linuxacme.voiletxterm"
    }
}
