# Code shrinking (R8) for the release build. It removes and renames what nothing in Java refers to,
# so what the Rust library or the system finds by name has to be kept here. scripts/android-release-test.py
# checks the Bridge rule against the Rust code. If you make Rust look up another Java class or method by
# name, add it here and extend that test.

# JNI, both ways. Rust finds the native methods by name (Java_nl_itsrene_tune_Bridge_<method>), and calls
# Bridge's static methods by name from its own threads (android/src/phone.rs, jni_str!("...")).
-keep class nl.itsrene.tune.Bridge { *; }
-keepclasseswithmembernames,includedescriptorclasses class * { native <methods>; }

# GameActivity: accesskit_winit reads the field mSurfaceView of GameActivity by name (the screen reader
# bridge), and the C glue of the games library finds its Java methods and nested classes by name.
-keep class com.google.androidgamesdk.** { *; }

# Not here on purpose: the classes the manifest names (activities, services, receivers) are kept by the
# build itself; accesskit_android and cpal only call classes of the system.
