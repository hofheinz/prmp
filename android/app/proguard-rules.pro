# Libraries (OkHttp, kotlinx.serialization, Media3, Navigation, Coil) ship
# their own consumer rules. Keep our serializable API models and routes intact
# for kotlinx.serialization.
-keepclassmembers @kotlinx.serialization.Serializable class io.github.hofheinz.prmp.** {
    *** Companion;
    *** INSTANCE;
    kotlinx.serialization.KSerializer serializer(...);
}
-keep,includedescriptorclasses class io.github.hofheinz.prmp.**$$serializer { *; }

# Readable stack traces in bug reports.
-keepattributes SourceFile,LineNumberTable
-renamesourcefileattribute SourceFile

# The Google code scanner (ML Kit through Play services) talks to a module
# loaded by Play services; keep its classes unobfuscated so that nothing it
# looks up by name goes missing in the shrunk release build.
-keep class com.google.mlkit.** { *; }
-keep class com.google.android.gms.internal.mlkit_code_scanner.** { *; }
-keep class com.google.android.gms.internal.mlkit_vision_barcode.** { *; }
-keep class com.google.android.gms.common.internal.safeparcel.** { *; }
