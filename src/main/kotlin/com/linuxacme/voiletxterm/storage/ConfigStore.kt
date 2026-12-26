package com.linuxacme.voiletxterm.storage

import com.linuxacme.voiletxterm.model.AppConfig
import com.linuxacme.voiletxterm.model.SessionProfile
import kotlinx.serialization.encodeToString
import kotlinx.serialization.json.Json
import java.nio.file.Files
import java.nio.file.Path
import java.nio.file.Paths
import java.nio.file.StandardCopyOption

class ConfigStore(
    val configDir: Path = defaultConfigDir()
) {
    private val json = Json {
        prettyPrint = true
        ignoreUnknownKeys = true
        encodeDefaults = true
    }

    private val configFile: Path get() = configDir.resolve("config.json")
    private val sessionsFile: Path get() = configDir.resolve("sessions.json")

    fun loadConfig(): AppConfig {
        return try {
            if (!Files.exists(configFile)) return AppConfig()
            val raw = Files.readString(configFile)
            json.decodeFromString<AppConfig>(raw)
        } catch (_: Exception) {
            AppConfig()
        }
    }

    fun saveConfig(config: AppConfig) {
        Files.createDirectories(configDir)
        atomicWrite(configFile, json.encodeToString(config))
    }

    fun loadSessions(): List<SessionProfile> {
        return try {
            if (!Files.exists(sessionsFile)) return emptyList()
            val raw = Files.readString(sessionsFile)
            json.decodeFromString<List<SessionProfile>>(raw)
        } catch (_: Exception) {
            emptyList()
        }
    }

    fun saveSessions(sessions: List<SessionProfile>) {
        Files.createDirectories(configDir)
        atomicWrite(sessionsFile, json.encodeToString(sessions))
    }

    private fun atomicWrite(target: Path, content: String) {
        val tmp = target.resolveSibling(target.fileName.toString() + ".tmp")
        Files.writeString(tmp, content)
        try {
            Files.move(tmp, target, StandardCopyOption.REPLACE_EXISTING, StandardCopyOption.ATOMIC_MOVE)
        } catch (_: Exception) {
            Files.move(tmp, target, StandardCopyOption.REPLACE_EXISTING)
        }
    }

    companion object {
        fun defaultConfigDir(): Path {
            val os = System.getProperty("os.name").lowercase()
            if (os.contains("win")) {
                val appData = System.getenv("APPDATA")
                if (!appData.isNullOrBlank()) {
                    return Paths.get(appData, "VoiletXterm")
                }
            }
            val xdg = System.getenv("XDG_CONFIG_HOME")
            if (!xdg.isNullOrBlank()) {
                return Paths.get(xdg, "VoiletXterm")
            }
            return Paths.get(System.getProperty("user.home"), ".config", "VoiletXterm")
        }
    }
}
