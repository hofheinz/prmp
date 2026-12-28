#include "cardfiles.h"

#include <QDir>
#include <QFile>
#include <QImage>
#include <QTemporaryDir>
#include <QTest>

using namespace Qt::StringLiterals;

namespace
{
void write(const QString &path, const QByteArray &data)
{
    QFile f(path);
    QVERIFY(f.open(QFile::WriteOnly));
    f.write(data);
}

QStringList names(const QList<CardFile> &files)
{
    QStringList out;
    for (const auto &f : files) {
        out.append(f.name());
    }
    return out;
}
}

class CardFilesTest : public QObject
{
    Q_OBJECT

private Q_SLOTS:
    /// As the player makes them (prmp-photos, library.rs): with others, no
    /// photo of a card would be known.
    void fingerprints()
    {
        QTemporaryDir dir;
        const auto path = dir.filePath(u"a"_s);
        write(path, "abc");
        QCOMPARE(CardFiles::fingerprint(path), u"3-ba7816bf8f01cfea414140de5dae2223"_s);
        QCOMPARE(CardFiles::sha256(path), u"ba7816bf8f01cfea414140de5dae2223b00361a396177a9cb410ff61f20015ad"_s);
        // Only the start counts, and the size.
        QByteArray large(70'000, 'x');
        write(path, large);
        const auto one = CardFiles::fingerprint(path);
        large[69'999] = 'y';
        write(path, large);
        QCOMPARE(CardFiles::fingerprint(path), one);
        write(path, large + 'x');
        QCOMPARE_NE(CardFiles::fingerprint(path), one);
        QCOMPARE(CardFiles::fingerprint(dir.filePath(u"none"_s)), QString());
    }

    void datesInNames()
    {
        QCOMPARE(CardFiles::dateIn(u"PXL_20260712_123910123.jpg"_s), u"2026-07-12T12:39:10"_s);
        QCOMPARE(CardFiles::dateIn(u"IMG-20260712-WA0001.jpg"_s), u"2026-07-12T00:00:00"_s);
        QCOMPARE(CardFiles::dateIn(u"2026-07-12 12.39.10.jpg"_s), u"2026-07-12T12:39:10"_s);
        QCOMPARE(CardFiles::dateIn(u"IMG_4711.JPG"_s), QString());
        QCOMPARE(CardFiles::dateIn(u"20260231_120000.jpg"_s), QString());
        QCOMPARE(CardFiles::dateIn(u"1202607120.jpg"_s), QString());
    }

    void readsACard()
    {
        QTemporaryDir dir;
        QDir(dir.path()).mkpath(u"DCIM/100CAMER"_s);
        QDir(dir.path()).mkpath(u"DCIM/.thumbnails"_s);
        const auto in = [&dir](const QString &name) {
            return dir.filePath(u"DCIM/"_s + name);
        };
        QImage(8, 8, QImage::Format_RGB32).save(in(u"100CAMER/20260713_100000.JPG"_s), "JPG");
        write(in(u"100CAMER/20260712_100000.jpg"_s), "not really");
        write(in(u"100CAMER/20260712_100000.CR3"_s), "raw");
        write(in(u"100CAMER/MVI_20260711.MP4"_s), "film");
        write(in(u"100CAMER/._20260712_100000.jpg"_s), "a Mac was here");
        write(in(u"100CAMER/index.dat"_s), "of the camera");
        write(in(u".thumbnails/20260712_100000.jpg"_s), "small");
        const auto all = CardFiles::read({dir.path()}, [](int) {
            return false;
        });
        QCOMPARE(names(all), (QStringList{u"MVI_20260711.MP4"_s, u"20260712_100000.CR3"_s, u"20260712_100000.jpg"_s, u"20260713_100000.JPG"_s}));
        QVERIFY(!all[0].photo && !all[1].photo && all[2].photo);
        QCOMPARE(all[2].bytes, 10);
        // One file on its own; and nothing after "stop".
        QCOMPARE(CardFiles::read({all[2].path}, [](int) { return false; }).size(), 1);
        QCOMPARE(CardFiles::read({dir.path()}, [](int) { return true; }).size(), 0);
    }

    void rawFilesGoWithTheirPhotos()
    {
        const auto file = [](const QString &name, bool photo, CardFile::Known known = CardFile::New) {
            CardFile f;
            f.path = u"/card/"_s + name;
            f.photo = photo;
            f.known = known;
            return f;
        };
        const QList<CardFile> all{
            file(u"1.JPG"_s, true),
            file(u"1.CR3"_s, false),
            file(u"2.JPG"_s, true),
            file(u"2.CR3"_s, false),
            file(u"3.JPG"_s, true, CardFile::There),
            file(u"3.CR3"_s, false),
            file(u"4.CR3"_s, false, CardFile::There),
            file(u"5.MP4"_s, false),
        };
        // 2 is not wanted, 3 came without its raw file.
        QCOMPARE(names(CardFiles::toCopy(all, {u"/card/1.JPG"_s}, true)), (QStringList{u"1.JPG"_s, u"1.CR3"_s, u"3.CR3"_s, u"5.MP4"_s}));
        QCOMPARE(names(CardFiles::toCopy(all, {u"/card/1.JPG"_s, u"/card/3.JPG"_s}, false)), (QStringList{u"1.JPG"_s, u"3.JPG"_s}));
        QVERIFY(CardFiles::toCopy(all, {}, false).isEmpty());
    }
};

QTEST_GUILESS_MAIN(CardFilesTest)

#include "cardfilestest.moc"
