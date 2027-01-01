plugins {
    id("com.android.application") version "8.11.1"
    id("org.jetbrains.kotlin.android") version "2.1.21"
}

android {
    namespace = "dev.accoverlay.mobile"
    compileSdk = 36
    buildToolsVersion = "36.0.0"
    ndkVersion = "28.2.13676358"
    defaultConfig {
        applicationId = "dev.accoverlay.mobile"
        minSdk = 26
        targetSdk = 36
        versionCode = 4
        versionName = "0.3.0-beta.1"
        buildConfigField("String", "CHANNEL", if (versionName!!.contains("-")) "\"beta\"" else "\"stable\"")
    }
    buildFeatures { buildConfig = true }
    compileOptions {
        sourceCompatibility = JavaVersion.VERSION_17
        targetCompatibility = JavaVersion.VERSION_17
    }
    sourceSets["main"].jniLibs.srcDir(layout.buildDirectory.dir("rustJni"))
    buildTypes {
        release {
            isMinifyEnabled = true
            isShrinkResources = true
            proguardFiles(getDefaultProguardFile("proguard-android-optimize.txt"))
            // Opt in only for on-device performance tests. Distribution builds stay unsigned.
            if (providers.gradleProperty("localSigning").orNull == "true") {
                signingConfig = signingConfigs.getByName("debug")
            }
        }
    }
}

kotlin { jvmToolchain(17) }

dependencies {
    implementation("androidx.activity:activity:1.10.1")
    implementation("com.journeyapps:zxing-android-embedded:4.3.0")
    testImplementation("junit:junit:4.13.2")
    testImplementation("org.json:json:20250517")
}

// Build the same Rust scene and widget implementation as the Windows app.
// The linker is the NDK's clang, no cargo plugins or system C toolchains needed.
val targets = mapOf(
    "armeabi-v7a" to "armv7-linux-androideabi",
    "arm64-v8a" to "aarch64-linux-android",
    "x86_64" to "x86_64-linux-android",
)
val nativeDir = rootProject.file("native")
val cargoOut = layout.buildDirectory.dir("cargo")
val nativeTasks = targets.map { (abi, triple) ->
    val library = layout.buildDirectory.file("rustJni/$abi/libovelair_mobile.so")
    tasks.register<Exec>("cargo_" + abi.replace('-', '_')) {
        workingDir = nativeDir
        inputs.files(fileTree(nativeDir) { include("src/**", "Cargo.*") },
            rootProject.fileTree("../src-tauri/src/hud"),
            rootProject.files("../src/widgets/catalog-data.json", "../src/widgets/appearance.json", "../src/locales.en.json"))
        outputs.file(library)
        val os = System.getProperty("os.name")
        val host = when {
            os.startsWith("Windows") -> "windows-x86_64"
            os.startsWith("Mac") -> "darwin-x86_64"
            else -> "linux-x86_64"
        }
        val compiler = if (host.startsWith("windows")) "clang.exe" else "clang"
        val target = triple.replace("armv7-", "armv7a-")
        val linker = androidComponents.sdkComponents.ndkDirectory.map {
            it.file("toolchains/llvm/prebuilt/$host/bin/$compiler").asFile
        }
        commandLine("cargo", "build", "--release", "--locked", "--target", triple)
        doFirst {
            environment("CARGO_TARGET_DIR", cargoOut.get().asFile)
            environment("CARGO_TARGET_" + triple.uppercase().replace('-', '_') + "_LINKER", linker.get())
            environment("RUSTFLAGS", "-C link-arg=--target=${target}26 -C link-arg=-Wl,-z,max-page-size=16384")
        }
        doLast {
            val dest = library.get().asFile
            dest.parentFile.mkdirs()
            cargoOut.get().file("$triple/release/libovelair_mobile.so").asFile.copyTo(dest, overwrite = true)
        }
    }
}

tasks.named("preBuild") { dependsOn(nativeTasks) }

// JVM tests run the actual JNI library, including the complete widget catalog.
val hostNative = tasks.register<Exec>("cargoHostTest") {
    workingDir = nativeDir
    environment("CARGO_TARGET_DIR", cargoOut.get().asFile)
    commandLine("cargo", "build", "--locked")
}
tasks.withType<Test>().configureEach {
    dependsOn(hostNative)
    systemProperty("java.library.path", cargoOut.get().dir("debug").asFile.absolutePath)
    systemProperty("ovelair.loopback", providers.gradleProperty("loopback").orNull ?: "false")
    inputs.dir("src/main/assets")
    inputs.dir(nativeDir.resolve("src"))
    inputs.dir(rootProject.file("../src-tauri/src/hud"))
    if (project.hasProperty("loopback")) outputs.upToDateWhen { false }
}
