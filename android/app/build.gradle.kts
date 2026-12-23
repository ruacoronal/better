plugins {
    id("com.android.application")
    id("org.jetbrains.kotlin.plugin.compose")
    id("com.google.devtools.ksp")
}

// Windows'un yol uzunluğu sınırı: derleme çıktısı istenirse kısa bir klasöre alınır.
System.getenv("BETTER_DERLEME")?.let { layout.buildDirectory.set(file(it)) }

android {
    namespace = "io.github.ruacoronal.better"
    compileSdk {
        version = release(37) { minorApiLevel = 1 }
    }
    buildToolsVersion = "37.0.0"
    defaultConfig {
        applicationId = "io.github.ruacoronal.better"
        minSdk = 30
        targetSdk = 36
        versionCode = 2
        versionName = "1.1.0"
        testInstrumentationRunner = "androidx.test.runner.AndroidJUnitRunner"
    }
    buildTypes {
        debug { ndk { abiFilters += "x86_64" } }
        release {
            // Tanıma motorları her işlemci için ayrı dosyadır; dağıtılan APK yalnız 64 bit ARM taşır. Öykünücü denemesi: BETTER_ABI=x86_64
            ndk { abiFilters += System.getenv("BETTER_ABI") ?: "arm64-v8a" }
            isMinifyEnabled = true
            isShrinkResources = true
            proguardFiles(getDefaultProguardFile("proguard-android-optimize.txt"), "proguard-rules.pro")
            // Mağaza anahtarı ayrıca üretilir; bu sürüm bilgisayarın deneme anahtarıyla imzalanır.
            signingConfig = signingConfigs.getByName("debug")
        }
    }
    buildFeatures {
        compose = true
        buildConfig = true
    }
    compileOptions {
        sourceCompatibility = JavaVersion.VERSION_21
        targetCompatibility = JavaVersion.VERSION_21
    }
    lint {
        abortOnError = true
        checkDependencies = false
    }
    packaging { resources.excludes += setOf("META-INF/*.version", "META-INF/{AL2.0,LGPL2.1}") }
}

dependencies {
    implementation(platform("androidx.compose:compose-bom:2026.12.00"))
    implementation("androidx.compose.ui:ui")
    implementation("androidx.compose.foundation:foundation")
    implementation("androidx.compose.animation:animation")
    implementation("androidx.compose.material3:material3")
    implementation("androidx.activity:activity-compose:1.13.1")
    implementation("androidx.core:core-ktx:1.20.0")
    implementation("androidx.lifecycle:lifecycle-viewmodel-compose:2.11.1")
    implementation("androidx.lifecycle:lifecycle-runtime-compose:2.11.1")
    implementation("androidx.exifinterface:exifinterface:1.4.2")
    implementation("androidx.room:room-runtime:2.8.5")
    ksp("androidx.room:room-compiler:2.8.5")
    val media3 = "1.11.2"
    implementation("androidx.media3:media3-exoplayer:$media3")
    implementation("androidx.media3:media3-ui:$media3")
    implementation("androidx.media3:media3-transformer:$media3")
    implementation("androidx.media3:media3-effect:$media3")
    val coil = "3.7.0"
    implementation("io.coil-kt.coil3:coil-compose:$coil")
    implementation("io.coil-kt.coil3:coil-gif:$coil")
    implementation("com.google.zxing:core:3.6.0")
    // Üçü de telefonda çalışır; INTERNET izni bildirimde silinir.
    // Model uygulamanın içinde; LiteRT'nin Play'den model indiren takımı (WorkManager, açılışta çalışma izni) alınmaz.
    implementation("com.google.ai.edge.litert:litert:2.4.2") { exclude(group = "com.google.android.play") }
    implementation("com.google.mlkit:text-recognition:16.0.1")
    implementation("com.google.mlkit:image-labeling:17.0.9")
    testImplementation("junit:junit:4.13.2")
}
