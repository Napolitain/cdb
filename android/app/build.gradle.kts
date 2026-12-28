import javax.inject.Inject
import org.gradle.process.ExecOperations

plugins {
    id("com.android.application")
    id("org.jetbrains.kotlin.plugin.compose")
}

android {
    namespace = "io.github.napolitain.cdb"
    compileSdk { version = release(37) { minorApiLevel = 2 } }
    buildToolsVersion = "37.0.0"
    ndkVersion = "30.0.16248370"
    defaultConfig {
        applicationId = "io.github.napolitain.cdb"
        minSdk = 33
        targetSdk = 37
        versionCode = 1
        versionName = "0.1.0"
        ndk { abiFilters += "arm64-v8a" }
        buildConfigField("boolean", "SIMULATED", "false")
    }
    buildTypes {
        // A second app beside the real one, which can only talk to a simulated camera.
        create("simulated") {
            initWith(getByName("debug"))
            applicationIdSuffix = ".simulated"
            buildConfigField("boolean", "SIMULATED", "true")
        }
    }
    compileOptions {
        sourceCompatibility = JavaVersion.VERSION_17
        targetCompatibility = JavaVersion.VERSION_17
    }
    buildFeatures {
        compose = true
        buildConfig = true
    }
    testOptions { unitTests.isIncludeAndroidResources = true }
    lint {
        abortOnError = true
        warningsAsErrors = true
        // Upgrades are deliberate, and must not break a build that worked yesterday.
        disable += setOf("GradleDependency", "NewerVersionAvailable", "AndroidGradlePluginVersion")
        // Only phones are supported.
        disable += "ChromeOsAbiSupport"
    }
}

dependencies {
    // Needed by the Kotlin code that UniFFI writes.
    implementation("net.java.dev.jna:jna:5.19.1@aar")

    implementation(platform("androidx.compose:compose-bom:2026.12.00"))
    implementation("androidx.compose.foundation:foundation")
    implementation("androidx.activity:activity-compose:1.13.1")

    // Draws the screens on a computer.
    testImplementation(platform("androidx.compose:compose-bom:2026.12.00"))
    testImplementation("androidx.compose.ui:ui-test-junit4")
    debugImplementation("androidx.compose.ui:ui-test-manifest")
    testImplementation("junit:junit:4.13.2")
    testImplementation("org.robolectric:robolectric:4.16")
}

/** Compiles the Rust bridge and writes its Kotlin side. Cargo decides what is out of date. */
abstract class BuildBridge : DefaultTask() {
    @get:Inject abstract val exec: ExecOperations
    @get:Internal abstract val bridge: DirectoryProperty
    @get:Internal abstract val ndk: DirectoryProperty
    @get:Input abstract val minSdk: Property<Int>
    @get:Input abstract val simulated: Property<Boolean>
    @get:OutputDirectory abstract val libraries: DirectoryProperty
    @get:OutputDirectory abstract val kotlin: DirectoryProperty

    private fun cargo(vararg arguments: String, environment: Map<String, String> = mapOf()) {
        exec.exec {
            workingDir(bridge)
            commandLine("cargo", *arguments)
            environment(environment)
        }
    }

    @TaskAction
    fun build() {
        val target = "aarch64-linux-android"
        val hosts = ndk.dir("toolchains/llvm/prebuilt").get().asFile.listFiles().orEmpty()
        val linker = hosts.single { it.isDirectory }.resolve("bin/$target${minSdk.get()}-clang")
        // Apart, so that the simulated camera can never end up in the real app.
        val output = if (simulated.get()) "target/simulated" else "target"
        val features = if (simulated.get()) arrayOf("--features", "fake") else arrayOf()
        cargo(
            "build", "--locked", "--release", "--lib", "--target", target, "--target-dir", output, *features,
            environment = mapOf("CARGO_TARGET_AARCH64_LINUX_ANDROID_LINKER" to linker.path),
        )
        val library = bridge.file("$output/$target/release/libcdb_android.so").get().asFile
        library.copyTo(libraries.file("arm64-v8a/${library.name}").get().asFile, overwrite = true)
        cargo(
            "run", "--locked", "--quiet", "--features", "bindgen", "--bin", "bindgen", "--",
            "generate", "--library", library.path, "--language", "kotlin", "--no-format",
            "--out-dir", kotlin.get().asFile.path,
        )
    }
}

androidComponents {
    fun bridge(name: String, simulate: Boolean) = tasks.register<BuildBridge>(name) {
        simulated = simulate
        bridge = rootProject.layout.projectDirectory.dir("bridge")
        ndk = sdkComponents.ndkDirectory
        minSdk = 33
        outputs.upToDateWhen { false }
    }
    val real = bridge("buildBridge", false)
    val simulated = bridge("buildSimulatedBridge", true)
    onVariants { variant ->
        val buildBridge = if (variant.buildType == "simulated") simulated else real
        variant.sources.jniLibs?.addGeneratedSourceDirectory(buildBridge, BuildBridge::libraries)
        variant.sources.kotlin?.addGeneratedSourceDirectory(buildBridge, BuildBridge::kotlin)
    }
}
