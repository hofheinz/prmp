plugins {
    alias(libs.plugins.android.application)
    alias(libs.plugins.kotlin.compose)
    alias(libs.plugins.kotlin.serialization)
}

// Release signing comes from the environment (CI secrets); without it the
// release build is signed with the debug key so that it still installs.
val keystorePath: String? = System.getenv("PRMP_KEYSTORE")?.takeIf { it.isNotBlank() }

android {
    namespace = "io.github.hofheinz.prmp"
    compileSdk {
        version = release(37) { minorApiLevel = 2 }
    }

    defaultConfig {
        applicationId = "io.github.hofheinz.prmp"
        minSdk = 29
        targetSdk = 36
        versionCode = System.getenv("PRMP_VERSION_CODE")?.toIntOrNull() ?: 1
        // One version for the player and the app: player/Cargo.toml's; CI adds its build number.
        val base = rootDir.resolve("../player/Cargo.toml").readLines()
            .first { it.startsWith("version = ") }.substringAfter('"').substringBefore('"')
        versionName = base + "-" + (System.getenv("PRMP_BUILD") ?: "dev")
        testInstrumentationRunner = "androidx.test.runner.AndroidJUnitRunner"
    }

    signingConfigs {
        if (keystorePath != null) {
            create("release") {
                storeFile = file(keystorePath)
                storePassword = System.getenv("PRMP_KEYSTORE_PASSWORD")
                keyAlias = System.getenv("PRMP_KEY_ALIAS")
                keyPassword = System.getenv("PRMP_KEY_PASSWORD")
                System.getenv("PRMP_KEYSTORE_TYPE")?.takeIf { it.isNotBlank() }?.let { storeType = it }
            }
        }
    }

    buildTypes {
        release {
            isMinifyEnabled = true
            isShrinkResources = true
            proguardFiles(getDefaultProguardFile("proguard-android-optimize.txt"), "proguard-rules.pro")
            signingConfig = signingConfigs.findByName("release") ?: signingConfigs.getByName("debug")
        }
        debug {
            applicationIdSuffix = ".debug"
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

    testOptions {
        // android.jar stubs return defaults instead of throwing (e.g. android.util.Log).
        unitTests.isReturnDefaultValues = true
        // Compose UI tests on the JVM (Robolectric), e.g. dragging in lists.
        unitTests.isIncludeAndroidResources = true
    }

    packaging {
        resources.excludes += setOf("META-INF/{AL2.0,LGPL2.1}", "META-INF/versions/9/OSGI-INF/MANIFEST.MF")
    }
}

dependencies {
    implementation(libs.androidx.core.ktx)
    implementation(libs.androidx.activity.compose)
    implementation(libs.androidx.lifecycle.runtime.compose)
    implementation(libs.androidx.lifecycle.viewmodel.compose)
    implementation(libs.androidx.lifecycle.process)
    implementation(libs.androidx.navigation.compose)
    implementation(platform(libs.compose.bom))
    implementation(libs.compose.ui)
    implementation(libs.compose.ui.tooling.preview)
    implementation(libs.compose.material3)
    implementation(libs.compose.material.icons)
    implementation(libs.compose.adaptive.navigation.suite)
    implementation(libs.media3.session)
    implementation(libs.media3.common)
    implementation(libs.okhttp)
    implementation(libs.coil.compose)
    implementation(libs.coil.network.okhttp)
    implementation(libs.kotlinx.serialization.json)
    implementation(libs.kotlinx.coroutines.android)
    implementation(libs.kotlinx.coroutines.guava)
    implementation(libs.camera.camera2)
    implementation(libs.camera.lifecycle)
    implementation(libs.camera.view)
    implementation(libs.zxing.core)
    debugImplementation(libs.compose.ui.tooling)

    testImplementation(libs.junit)
    testImplementation(libs.kotlinx.coroutines.test)
    testImplementation(libs.okhttp.mockwebserver)
    testImplementation(libs.okhttp.tls)
    testImplementation(libs.robolectric)
    testImplementation(platform(libs.compose.bom))
    testImplementation(libs.compose.ui.test.junit4)
    debugImplementation(libs.compose.ui.test.manifest)
}

// The live end-to-end test depends on the player it is pointed at.
tasks.withType<Test>().configureEach {
    // Show why a test failed (the assertion message) in the build log.
    testLogging {
        events("failed")
        exceptionFormat = org.gradle.api.tasks.testing.logging.TestExceptionFormat.FULL
    }
    inputs.property("prmpE2eUri", providers.environmentVariable("PRMP_E2E_URI").orElse(""))
}
