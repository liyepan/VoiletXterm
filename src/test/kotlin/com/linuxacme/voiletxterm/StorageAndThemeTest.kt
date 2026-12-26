package com.linuxacme.voiletxterm

import com.linuxacme.voiletxterm.model.AppConfig
import com.linuxacme.voiletxterm.model.Protocol
import com.linuxacme.voiletxterm.model.SeedPalette
import com.linuxacme.voiletxterm.model.SessionProfile
import com.linuxacme.voiletxterm.model.ThemeMode
import com.linuxacme.voiletxterm.storage.ConfigStore
import com.linuxacme.voiletxterm.storage.CredentialStore
import com.linuxacme.voiletxterm.ui.VoiletThemeResolver
import org.junit.jupiter.api.Assertions.assertEquals
import org.junit.jupiter.api.Assertions.assertFalse
import org.junit.jupiter.api.Assertions.assertNull
import org.junit.jupiter.api.Assertions.assertTrue
import org.junit.jupiter.api.Test
import org.junit.jupiter.api.io.TempDir
import java.nio.file.Files
import java.nio.file.Path

class StorageAndThemeTest {

    @Test
    fun configAndSessionsPersistWithoutPlaintextPasswords(@TempDir tmp: Path) {
        val store = ConfigStore(tmp)
        val creds = CredentialStore(tmp)

        val cfg = AppConfig(
            themeMode = ThemeMode.DARK,
            seedPalette = SeedPalette.EMERALD,
            fontSizeSp = 16f,
            scrollbackLines = 10000
        )
        store.saveConfig(cfg)
        assertEquals(cfg, store.loadConfig())

        val profile = SessionProfile(
            name = "Prod Server",
            protocol = Protocol.SSH,
            host = "192.168.1.50",
            port = 22,
            username = "root",
            hasSavedPassword = true
        )
        val secretValue = "SuperSecret_UnitTest_Only_9981!"
        creds.savePassword(profile.id, secretValue)
        store.saveSessions(listOf(profile))

        val rawJson = Files.readString(tmp.resolve("sessions.json"))
        assertFalse(rawJson.contains(secretValue), "sessions.json must never contain plaintext passwords")
        assertEquals(listOf(profile), store.loadSessions())
        assertEquals(secretValue, creds.loadPassword(profile.id))

        creds.deletePassword(profile.id)
        assertNull(creds.loadPassword(profile.id))
    }

    @Test
    fun themeModeAndSeedPalettesResolveProperly() {
        assertTrue(VoiletThemeResolver.resolveDarkTheme(ThemeMode.DARK, systemIsDark = false, hourOfDay = 12))
        assertFalse(VoiletThemeResolver.resolveDarkTheme(ThemeMode.LIGHT, systemIsDark = true, hourOfDay = 23))
        assertFalse(VoiletThemeResolver.resolveDarkTheme(ThemeMode.AUTO, systemIsDark = true, hourOfDay = 10))
        assertTrue(VoiletThemeResolver.resolveDarkTheme(ThemeMode.AUTO, systemIsDark = false, hourOfDay = 20))
        assertTrue(VoiletThemeResolver.resolveDarkTheme(ThemeMode.SYSTEM, systemIsDark = true, hourOfDay = 10))

        for (seed in SeedPalette.entries) {
            val light = VoiletThemeResolver.colorSchemeFor(seed, dark = false)
            val dark = VoiletThemeResolver.colorSchemeFor(seed, dark = true)
            assertTrue(light.primary != dark.primary)
        }
    }
}
