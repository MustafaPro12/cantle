# Cantle Yol Haritası

Ayrıntılı plan, efor tahminleri ve çıkış kriterleri için [Cantle Proje Planı](docs/plan/Cantle-Proje-Plani.md) belgesine bakın.

| Faz | Sürüm | Ana çıktı |
|---|---|---|
| 0. Temel | — | Dil referansı taslağı, gramer, RFC'ler, karar günlüğü |
| 1. Kıvılcım | 0.1 | Dil çekirdeği, GC'siz bellek modeli, LLVM, C FFI, `cantle` CLI, dar standart kütüphane, ilk LSP |
| 2. Araçlar | 0.2–0.3 | `region`, dinamik arayüzler, wasm, paket yöneticisi ve kayıt defteri alfa, tam LSP, hata ayıklayıcı, REPL, C++ köprüsü, async/aktörler |
| 3. Yapay zeka | 0.4 | Tensörler, `grad`, `cantle-ml`, GPU (SPIR-V), Python köprüsü, ONNX/DLPack, WASM Component |
| 4. Cantle UI | 0.5 | Masaüstü arayüz araç seti: 25 widget, sıcak yeniden yükleme, denetçi, erişilebilirlik |
| 5. Oyun | 0.6 | ECS, 2D render, ses, varlık boru hattı, örnek oyun; Cantle UI web |
| 6. Olgunluk | 0.7–1.0 | Mobil, JVM/.NET köprüleri, dil referansı 1.0, kararlılık, güvenlik denetimi |
