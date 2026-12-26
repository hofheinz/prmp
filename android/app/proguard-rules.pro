# Libraries (OkHttp, kotlinx.serialization, Media3, Navigation, Coil) ship
# their own consumer rules. Keep our serializable API models and routes intact
# for kotlinx.serialization.
-keepclassmembers @kotlinx.serialization.Serializable class io.github.hofheinz.prmp.** {
    *** Companion;
    *** INSTANCE;
    kotlinx.serialization.KSerializer serializer(...);
}
-keep,includedescriptorclasses class io.github.hofheinz.prmp.**$$serializer { *; }

# Readable stack traces in bug reports: the source is public, so shortened
# names hide nothing.
-dontobfuscate
-keepattributes SourceFile,LineNumberTable
-renamesourcefileattribute SourceFile
