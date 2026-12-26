import org.jetbrains.compose.desktop.application.dsl.TargetFormat

plugins {
    kotlin("jvm") version "2.1.10"
    kotlin("plugin.compose") version "2.1.10"
    kotlin("plugin.serialization") version "2.1.10"
    id("org.jetbrains.compose") version "1.7.3"
}

val appVersion: String = providers.gradleProperty("app.version").orElse("2.0.0").get()
group = "com.linuxacme.voiletxterm"
version = appVersion

kotlin {
    jvmToolchain(17)
}

dependencies {
    implementation(compose.desktop.currentOs)
    implementation(compose.material3)
    implementation(compose.materialIconsExtended)

    implementation("org.jetbrains.kotlinx:kotlinx-coroutines-core:1.9.0")
    implementation("org.jetbrains.kotlinx:kotlinx-coroutines-swing:1.9.0")
    implementation("org.jetbrains.kotlinx:kotlinx-serialization-json:1.7.3")

    implementation("org.jetbrains.pty4j:pty4j:0.13.4")
    implementation("org.jetbrains.jediterm:jediterm-core:3.57")
    implementation("com.fazecast:jSerialComm:2.11.0")
    implementation("org.slf4j:slf4j-nop:2.0.16")

    testImplementation(kotlin("test"))
    testImplementation("org.junit.jupiter:junit-jupiter:5.11.3")
}

sourceSets {
    main {
        resources.srcDir("resources")
    }
}

tasks.test {
    useJUnitPlatform()
}

// Generate VersionInfo.kt or resource properties with app version
val generateVersionResource by tasks.registering {
    val outDir = layout.buildDirectory.dir("generated-resources")
    inputs.property("version", appVersion)
    outputs.dir(outDir)
    doLast {
        val dir = outDir.get().asFile
        dir.mkdirs()
        dir.resolve("voiletxterm-version.properties").writeText("version=$appVersion\n")
    }
}

sourceSets.main {
    resources.srcDir(generateVersionResource)
}

// Copy all runtime JARs + app JAR to build/app-libs for Linux portable staging
val copyAppLibs by tasks.registering(Sync::class) {
    dependsOn(tasks.jar)
    from(tasks.jar)
    from(configurations.runtimeClasspath)
    into(layout.buildDirectory.dir("app-libs"))
}

compose.desktop {
    application {
        mainClass = "com.linuxacme.voiletxterm.MainKt"
        nativeDistributions {
            targetFormats(TargetFormat.AppImage)
            packageName = "VoiletXterm"
            packageVersion = appVersion
            description = "VoiletXterm - Compose Multiplatform Material 3 SSH / Telnet / Serial Terminal"
            vendor = "liyepan"
            copyright = "Copyright (c) 2026 liyepan"
            modules(
                "java.base",
                "java.desktop",
                "java.logging",
                "java.management",
                "java.naming",
                "java.net.http",
                "java.prefs",
                "java.sql",
                "jdk.unsupported",
                "jdk.crypto.ec"
            )
            windows {
                iconFile.set(project.file("packaging/voiletxterm.ico"))
                menuGroup = "VoiletXterm"
                perUserInstall = false
                upgradeUuid = "8d8b7b4e-3e3f-4c4b-9e6a-1f9a2d3c4b5e"
            }
            linux {
                iconFile.set(project.file("packaging/voiletxterm.png"))
                packageName = "voiletxterm"
            }
        }
    }
}
