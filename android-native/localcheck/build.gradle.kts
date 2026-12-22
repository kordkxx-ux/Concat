// The model that answers on a phone, tried on a computer against the app's
// own tools: what it calls for a plain request, and how long it takes. Not
// part of the app; `local-ai.yml` runs it by hand.
plugins {
    kotlin("jvm") version "2.3.0"
    application
}

dependencies {
    implementation("com.google.ai.edge.litertlm:litertlm-jvm:0.16.1")
    implementation("org.json:json:20250517")
}

kotlin.sourceSets.main {
    kotlin.setSrcDirs(listOf("src", "../app/src/main/java/app/concat/editor/ai"))
    kotlin.include("Main.kt", "EditTools.kt")
}

application { mainClass = "MainKt" }
