# ML Kit parçalarını manifestteki adlarından bulup boş kurucularıyla açar. R8 bu kurucuları görmez ve siler;
# o zaman yazı ve nesne tanıma yalnızca dağıtım sürümünde çalışmaz.
-keep class * implements com.google.firebase.components.ComponentRegistrar { <init>(); }

# LiteRT'nin alınmayan model indirme takımı (bkz. build.gradle.kts); uygulama yalnız Interpreter'ı kullanır.
-dontwarn com.google.android.play.core.**
