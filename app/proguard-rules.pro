# JNI-методы не обфусцируются в release при minify: имена нативных методов — контракт с Rust.
-keep class com.example.weighttracker.MainActivity {
    native <methods>;
}
