plugins {
    id("com.android.application")
    id("org.jetbrains.kotlin.plugin.compose")
}

/** Brings the launcher's own files into the app: the game list, and your friends server's address when there is one. */
abstract class CoveAssets : DefaultTask() {
    @get:InputFiles abstract val from: ConfigurableFileCollection
    @get:OutputDirectory abstract val out: DirectoryProperty
    @TaskAction fun run() {
        val d = out.get().asFile
        d.deleteRecursively(); d.mkdirs()
        from.files.filter { it.isFile }.forEach { it.copyTo(File(d, it.name), true) }
    }
}

android {
    namespace = "app.cove"
    compileSdk = 37
    defaultConfig {
        applicationId = "app.cove"
        minSdk = 28
        targetSdk = 36
        versionCode = 3
        versionName = "3.2.0"
    }
    buildTypes {
        release {
            isMinifyEnabled = true
            isShrinkResources = true
            proguardFiles(getDefaultProguardFile("proguard-android-optimize.txt"))
            // your own copy, not for a store: signed with this PC's key (~/.android/debug.keystore)
            signingConfig = signingConfigs.getByName("debug")
        }
    }
    compileOptions {
        sourceCompatibility = JavaVersion.VERSION_17
        targetCompatibility = JavaVersion.VERSION_17
    }
    buildFeatures { compose = true }
}

val coveAssets = tasks.register<CoveAssets>("coveAssets") {
    from.from(rootProject.file("../games.json"), rootProject.file("../friends-server.txt"))
}
androidComponents {
    onVariants { v -> v.sources.assets?.addGeneratedSourceDirectory(coveAssets, CoveAssets::out) }
}

dependencies {
    implementation(platform("androidx.compose:compose-bom:2026.09.00"))
    implementation("androidx.compose.ui:ui")
    implementation("androidx.compose.foundation:foundation")
    implementation("androidx.compose.material3:material3")
    implementation("androidx.activity:activity-compose:1.13.0")
    implementation("androidx.lifecycle:lifecycle-viewmodel-compose:2.9.4")
    implementation("androidx.core:core-ktx:1.19.1")
    implementation("androidx.window:window:1.5.0")
    implementation("io.coil-kt.coil3:coil-compose:3.6.3")
    implementation("io.coil-kt.coil3:coil-network-okhttp:3.6.3")
    implementation("com.squareup.okhttp3:okhttp:5.5.1")
    implementation("org.jetbrains.kotlinx:kotlinx-coroutines-android:1.11.0")
    testImplementation("junit:junit:4.13.2")
    testImplementation("org.json:json:20250517")
}
