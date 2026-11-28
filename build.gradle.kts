import org.jetbrains.kotlin.gradle.dsl.JvmTarget
import org.jetbrains.kotlin.gradle.tasks.KotlinCompilationTask

plugins {
    alias(libs.plugins.kotlinMultiplatform)
    alias(libs.plugins.androidKotlinMultiplatformLibrary)
    alias(libs.plugins.kotlinxSerialization)
    `maven-publish`
}

publishing {
    repositories {
        maven {
            name = "GitHubPackages"
            url = uri("https://maven.pkg.github.com/anto426-project/doc-engine-sdk")
            credentials {
                username = providers.environmentVariable("GITHUB_ACTOR").orNull
                password = providers.environmentVariable("GITHUB_TOKEN").orNull
            }
        }
        maven {
            name = "Staging"
            url = uri(rootProject.layout.buildDirectory.dir("maven-repository"))
        }
    }
}

group = "com.anto426"
version = providers.gradleProperty("sdkVersion")
    .orElse("1.0.${providers.environmentVariable("GITHUB_RUN_NUMBER").orElse("0-local").get()}")
    .get()

kotlin {
    tasks.withType<KotlinCompilationTask<*>>().configureEach {
        compilerOptions {
            freeCompilerArgs.add("-Xexpect-actual-classes")
        }
    }

    android {
        namespace = "com.anto426.docengine"
        compileSdk = libs.versions.android.compileSdk.get().toInt()
        minSdk = libs.versions.android.minSdk.get().toInt()

        withHostTest {}

        compilerOptions {
            jvmTarget.set(JvmTarget.JVM_21)
            moduleName.set("doc-engine-sdk")
        }

        optimization {
            minify = true
            keepRules.file("proguard-rules.pro")
            consumerKeepRules.publish = true
            consumerKeepRules.file("consumer-rules.pro")
        }
    }

    listOf(
        iosArm64(),
        iosSimulatorArm64(),
    ).forEach { iosTarget ->
        iosTarget.binaries.framework {
            baseName = "DocEngineSdk"
            isStatic = true
        }
    }

    sourceSets {
        commonMain.dependencies {
            implementation(libs.kotlinx.serialization.json)
            implementation(libs.kotlinx.coroutines.core)
        }

        commonTest.dependencies {
            implementation(libs.kotlin.test)
            implementation(libs.kotlinx.coroutines.test)
        }
    }
}

tasks.withType<Test>().configureEach {
    val osName = System.getProperty("os.name").lowercase()
    val hostLibName = when {
        osName.contains("win") -> "doc_engine.dll"
        osName.contains("mac") -> "libdoc_engine.dylib"
        else -> "libdoc_engine.so"
    }
    val hostLibFile = rootProject.file("rust/target/release/$hostLibName")
    if (hostLibFile.exists()) {
        systemProperty("doc.engine.native.lib", hostLibFile.absolutePath)
    }
}
