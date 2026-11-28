# Only runtime contracts belong here. Public SDK names do not need to survive
# the application's whole-program R8 pass. Dependencies supply their own rules.
-keepattributes Signature,InnerClasses,EnclosingMethod,*Annotation*

# JNI contract: preserve exact class name and native method signatures for libdoc_engine.so.
-keep class com.anto426.docengine.internal.NativeDocEngine {
    native <methods>;
}
