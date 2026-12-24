<img src="docs/icon.png" width="128" alt="">

# CAD Quick Look

Select a CAD file in Finder, press Space, and look at it in 3D. Zoom, move and
rotate it with a mouse or a trackpad. Free and open source.

![A machine part from a STEP file, in the isometric view](docs/preview.png)

[Türkçe](#türkçe)

## Formats

| Format | Extensions |
| --- | --- |
| STEP | `.step` `.stp` `.p21` `.stpz` |
| IGES | `.iges` `.igs` |
| Open CASCADE BREP | `.brep` `.brp` |
| STL (text and binary) | `.stl` |
| 3MF | `.3mf` |
| AMF | `.amf` |
| Wavefront OBJ | `.obj` |
| PLY | `.ply` |
| OFF | `.off` |

Colors are shown where the file has them. Finder also gets thumbnails.

## Install

Needs macOS 10.15 or later. One app runs on both Intel and Apple Silicon Macs.

### With Homebrew

```bash
brew install --cask furkansariboga/tap/cad-quick-look
```

```bash
open "/Applications/CAD Quick Look.app"
```

Open the app once, as above. This tells macOS about the Quick Look extension.
Homebrew does not run on macOS 10.15. There, use the zip.

The app is not notarized. The [cask](https://github.com/furkansariboga/homebrew-tap)
removes the quarantine mark of the download from this app, so Gatekeeper does
not check it. If you do not want this, use the zip.

To update:

```bash
brew upgrade --cask cad-quick-look
```

Open the app once after each upgrade too. The preview may not work before that.

To uninstall, first turn off the switch for STL, OBJ and PLY in the app, if you
turned it on. This gives these files back to Apple's viewer. Then run:

```bash
brew uninstall --cask cad-quick-look
```

### With the zip

1. Download `CADQuickLook-….zip` from the [releases](../../releases) and open it.
2. Move **CAD Quick Look** to your Applications folder.
3. Open the app once. This tells macOS about the Quick Look extension.
4. Select a CAD file in Finder and press Space.

The app is not notarized, because that needs a paid Apple account. If macOS
refuses to open it, choose **Open Anyway** in System Settings > Privacy &
Security, or run this in Terminal:

```bash
xattr -dr com.apple.quarantine "/Applications/CAD Quick Look.app"
```

### STL, OBJ and PLY on macOS 26 and later

New macOS versions show these formats with Apple's own viewer, which goes before
other apps. To use CAD Quick Look for them, open the app and turn on **Also use
CAD Quick Look for STL, OBJ and PLY**. This turns Apple's viewer off for your
user account. Apple's viewer also shows USD files, which then use an older
viewer from Apple. To undo this, open the app and turn the switch off.

## Controls

| | Trackpad | Mouse |
| --- | --- | --- |
| Rotate | Click and drag | Drag |
| Move | Two fingers | Right-drag, middle-drag or Shift-drag |
| Zoom | Pinch, or Option + two fingers | Wheel, or Option-drag |
| Turn the picture | Twist with two fingers | |
| Show everything | Double-click, or double-tap with two fingers | Double-click |

The bar at the bottom changes what dragging does, and has standard views.

## If the preview does not appear

- Open the app. It says whether the extension is active.
- Another CAD app can give your files its own type. See which type macOS uses:

  ```bash
  mdls -name kMDItemContentType part.step
  ```

  If CAD Quick Look does not know that type, please open an issue that names it.
- Restart Quick Look:

  ```bash
  qlmanage -r
  ```

## Privacy and safety

The app does not use the network. The extensions run in the macOS sandbox and
can only read the file that is shown. The readers for STL, 3MF, AMF, OBJ, PLY
and OFF are written in Rust, with unsafe code only at the border to C. STEP, IGES
and BREP use Open CASCADE, which is C++. It runs in a process of its own, in a
sandbox without any access to files, and it is ended when a damaged file keeps it
busy for too long. The tests also read damaged files.

## Build

Needs Xcode, Rust (with `rustup`) and CMake. The first build compiles Open
CASCADE and takes a while.

```bash
rustup target add aarch64-apple-darwin x86_64-apple-darwin
```

```bash
scripts/build.sh
```

This builds, runs the tests, and writes the app and the zip to `dist/`.
`scripts/install.sh` installs that app for your user account.
`scripts/uninstall.sh` removes it.

| Folder | What it holds |
| --- | --- |
| `core/` | Mesh readers, camera and thumbnail drawing, in Rust |
| `reader/` | The process that reads STEP, IGES and BREP, on top of Open CASCADE |
| `mac/` | App, preview extension and thumbnail extension, in Objective-C++ |
| `packaging/icon/` | The app icon; `scripts/make-icon.sh` makes it |
| `tests/` | Tests of the parts above |

`tests/verify_quicklook.py` checks the installed extension inside the system's
Quick Look. It needs a build with `-DCQL_DIAGNOSTICS=ON`: then it checks that the
model stays still. With `-DCQL_SELF_TEST=ON` too, that build moves the model by
itself, to check zoom, move and rotate.

macOS 10.15 is the build target, but no test has run on a 10.15 machine yet.
Reports are welcome.

## Contact

Report problems in the [issues](../../issues), or write to furkansaribogaci@gmail.com.

## License

[MIT](LICENSE). The app includes [Open CASCADE Technology](https://dev.opencascade.org)
under the LGPL 2.1 with an exception, and some Rust libraries. See
[third_party/NOTICES.md](third_party/NOTICES.md). Open CASCADE is part of
`Contents/Frameworks/libCADReader.dylib` in the app. To use a changed version, build it with
`scripts/build-occt.sh` and `scripts/build.sh`, or replace that library. Its source
code is also attached to the [releases](../../releases).

## Türkçe

Finder'da bir CAD dosyası seçin ve boşluk tuşuna basın: model 3D olarak açılır.
Fare veya trackpad ile yakınlaştırabilir, taşıyabilir ve döndürebilirsiniz.
Ücretsiz ve açık kaynaktır.

**Kurulum** (macOS 10.15 ve sonrası, Intel ve Apple Silicon için tek uygulama):

Homebrew ile:

```bash
brew install --cask furkansariboga/tap/cad-quick-look
```

```bash
open "/Applications/CAD Quick Look.app"
```

Uygulamayı yukarıdaki gibi bir kez açın. macOS, Quick Look eklentisini böyle bulur.
Homebrew macOS 10.15'te çalışmaz, orada zip dosyasını kullanın.

Uygulama Apple tarafından onaylanmış (notarized) değildir.
[Cask](https://github.com/furkansariboga/homebrew-tap), indirme sırasında konan
karantina işaretini bu uygulamadan kaldırır, bu yüzden Gatekeeper onu denetlemez.
Bunu istemiyorsanız zip dosyasını kullanın.

- Güncelleme: `brew upgrade --cask cad-quick-look`. Her güncellemeden sonra da uygulamayı
  bir kez açın, yoksa önizleme çalışmayabilir.
- Kaldırma: STL, OBJ ve PLY seçeneğini açtıysanız önce uygulamada kapatın. Böylece bu
  dosyalar Apple'ın görüntüleyicisine geri döner. Sonra
  `brew uninstall --cask cad-quick-look` komutunu çalıştırın.

Zip ile:

1. [Sürümler](../../releases) sayfasından zip dosyasını indirip açın.
2. **CAD Quick Look** uygulamasını Uygulamalar klasörüne taşıyın.
3. Uygulamayı bir kez açın. macOS izin vermezse Sistem Ayarları > Gizlilik ve
   Güvenlik bölümünde **Yine de Aç** seçeneğini kullanın.
4. Finder'da bir CAD dosyası seçip boşluk tuşuna basın.

**Kullanım:** Döndürmek için sürükleyin. Taşımak için trackpad'de iki parmağınızı
kaydırın ya da farede sağ tuşla sürükleyin. Yakınlaştırmak için iki parmağınızı
açıp kapatın ya da fare tekerleğini çevirin. Çift tıklama tüm modeli gösterir.

macOS 26 ve sonrasında STL, OBJ ve PLY dosyalarını Apple'ın kendi görüntüleyicisi
açar. Bunlar için de CAD Quick Look kullanmak isterseniz uygulamadaki seçeneği açın.
Bu seçenek açıkken USD dosyaları Apple'ın daha eski görüntüleyicisiyle açılır. Geri
almak için aynı seçeneği kapatın.

**İletişim:** [Issues](../../issues) sayfası veya furkansaribogaci@gmail.com
