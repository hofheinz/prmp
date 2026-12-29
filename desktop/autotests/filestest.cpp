#include "files.h"
#include "outgoing.h"
#include "own.h"

#include <QDir>
#include <QFile>
#include <QJsonDocument>
#include <QLocale>
#include <QTemporaryDir>
#include <QTest>

using namespace Qt::StringLiterals;

namespace
{
void write(const QString &path, const QByteArray &data = "x")
{
    QDir().mkpath(QFileInfo(path).path());
    QFile f(path);
    QVERIFY(f.open(QFile::WriteOnly));
    f.write(data);
}

QByteArray read(const QString &path)
{
    QFile f(path);
    return f.open(QFile::ReadOnly) ? f.readAll() : QByteArray();
}

CopyState state(const char *json)
{
    return CopyState::from(QJsonDocument::fromJson(json).object());
}
}

class FilesTest : public QObject
{
    Q_OBJECT

private Q_SLOTS:
    /// A photo's raw file and film go with it; another photo of the same name
    /// is one of its own.
    void whatBelongsTogether()
    {
        QTemporaryDir dir;
        for (const auto &f : {u"T/IMG_1.JPG"_s, u"T/IMG_1.CR3"_s, u"T/IMG_1.MOV"_s, u"T/IMG_10.CR3"_s, u"T/IMG_1.png"_s, u"T/IMG_1.txt"_s}) {
            write(dir.filePath(f));
        }
        auto all = Files::together(dir.path(), {u"T/IMG_1.JPG"_s});
        all.sort();
        QCOMPARE(all, (QStringList{dir.filePath(u"T/IMG_1.CR3"_s), dir.filePath(u"T/IMG_1.JPG"_s), dir.filePath(u"T/IMG_1.MOV"_s)}));
        // Each once.
        QCOMPARE(Files::together(dir.path(), {u"T/IMG_1.JPG"_s, u"T/IMG_1.png"_s}).size(), 4);
        // Notes of other programs, but not those about another photo.
        for (const auto &f : {u"IMG_1.JPG.xmp"_s, u"IMG_1.CR3.xmp"_s, u"IMG_1.xmp"_s, u"IMG_1.png.xmp"_s, u"IMG_1.edit.xmp"_s}) {
            write(dir.filePath(u"T/"_s + f));
        }
        all = Files::together(dir.path(), {u"T/IMG_1.JPG"_s});
        QCOMPARE(all.size(), 6);
        QVERIFY(all.contains(dir.filePath(u"T/IMG_1.JPG.xmp"_s)) && all.contains(dir.filePath(u"T/IMG_1.CR3.xmp"_s)) && all.contains(dir.filePath(u"T/IMG_1.xmp"_s)));
        QString taken;
        QStringList named;
        for (const auto &[from, to] : Files::names(dir.path(), {u"T/IMG_1.JPG"_s}, u"Sea"_s, &taken)) {
            named.append(QFileInfo(to).fileName());
        }
        named.sort();
        QCOMPARE(named, (QStringList{u"Sea.CR3"_s, u"Sea.CR3.xmp"_s, u"Sea.JPG"_s, u"Sea.JPG.xmp"_s, u"Sea.MOV"_s, u"Sea.xmp"_s}));
    }

    void newNames()
    {
        QTemporaryDir dir;
        for (const auto &f : {u"a.jpg"_s, u"a.cr3"_s, u"b.jpg"_s, u"Sea.jpg"_s}) {
            write(dir.filePath(f), f.toUtf8());
        }
        QString taken;
        // One keeps its end, and so does what belongs to it.
        const auto one = Files::names(dir.path(), {u"a.jpg"_s}, u"Lake"_s, &taken);
        QCOMPARE(one.size(), 2);
        QCOMPARE(one[0].second, dir.filePath(u"Lake.jpg"_s));
        QCOMPARE(one[1].second, dir.filePath(u"Lake.cr3"_s));
        // Several get numbers, in their order.
        const auto two = Files::names(dir.path(), {u"b.jpg"_s, u"a.jpg"_s}, u"Lake"_s, &taken);
        QCOMPARE(two.size(), 3);
        QCOMPARE(two[0].second, dir.filePath(u"Lake 1.jpg"_s));
        QCOMPARE(two[1].second, dir.filePath(u"Lake 2.jpg"_s));
        QVERIFY(taken.isEmpty());
        // A name that is taken by another file.
        QVERIFY(Files::names(dir.path(), {u"a.jpg"_s}, u"Sea"_s, &taken).isEmpty());
        QCOMPARE(taken, u"Sea.jpg"_s);

        QCOMPARE(Files::rename(two), QString());
        QCOMPARE(read(dir.filePath(u"Lake 1.jpg"_s)), "b.jpg");
        QCOMPARE(read(dir.filePath(u"Lake 2.cr3"_s)), "a.cr3");
        QVERIFY(!QFile::exists(dir.filePath(u"a.jpg"_s)));
        QCOMPARE(Files::rename(Files::back(two)), QString());
        QCOMPARE(read(dir.filePath(u"a.jpg"_s)), "a.jpg");
        QCOMPARE(QDir(dir.path()).entryList(QDir::Files | QDir::Hidden).size(), 4);
    }

    /// Those that take each other's names, and one that cannot be done.
    void allOrNone()
    {
        QTemporaryDir dir;
        write(dir.filePath(u"1.jpg"_s), "one");
        write(dir.filePath(u"2.jpg"_s), "two");
        const auto a = dir.filePath(u"1.jpg"_s);
        const auto b = dir.filePath(u"2.jpg"_s);
        QCOMPARE(Files::rename({{a, b}, {b, a}}), QString());
        QCOMPARE(read(a), "two");
        QCOMPARE(read(b), "one");
        QVERIFY(!Files::rename({{a, dir.filePath(u"3.jpg"_s)}, {dir.filePath(u"none.jpg"_s), b + u'x'}}).isEmpty());
        QCOMPARE(read(a), "two");
        QCOMPARE(QDir(dir.path()).entryList(QDir::Files | QDir::Hidden).size(), 2);
    }

    void whatIsAName()
    {
        QVERIFY(Files::isName(u"Sommer 2026 – See"_s));
        for (const auto &bad : {u""_s, u"  "_s, u".hidden"_s, u"a/b"_s, u"What?"_s, u"end."_s, u"a:b"_s}) {
            QVERIFY2(!Files::isName(bad), qPrintable(bad));
        }
    }

    /// The service knows folders by their photos; empty ones are found here.
    void emptyFolders()
    {
        // (In the C locale, 10 comes before 2.)
        QLocale::setDefault(QLocale(u"en_GB"_s));
        QTemporaryDir dir;
        for (const auto &d : {u"Albums"_s, u"Day 2"_s, u"Day 10/Boats"_s, u"Sea"_s, u".hidden"_s}) {
            QVERIFY(QDir(dir.path()).mkpath(d));
        }
        Folder day, sea;
        day.path = day.name = u"Day 10"_s;
        day.photos = 3;
        sea.path = sea.name = u"Sea"_s;
        sea.photos = 1;
        const auto all = Files::allFolders(dir.path(), {}, {day, sea});
        QCOMPARE(all.size(), 3);
        QCOMPARE(all[0].path, u"Day 2"_s);
        QCOMPARE(all[0].photos, 0);
        QCOMPARE(all[1].path, u"Day 10"_s);
        QCOMPARE(all[1].photos, 3);
        QCOMPARE(all[1].folders, 1);
        QCOMPARE(all[2].path, u"Sea"_s);
        const auto in = Files::allFolders(dir.path(), u"Day 10"_s, {});
        QCOMPARE(in.size(), 1);
        QCOMPARE(in[0].path, u"Day 10/Boats"_s);
        QCOMPARE(in[0].name, u"Boats"_s);
    }

    /// Files on the clipboard: named as the photos, by their kind, and none twice.
    void namesOfCopies()
    {
        QSet<QString> taken;
        QCOMPARE(Outgoing::nameFor(u"IMG_1.heic"_s, u"image/heic"_s, &taken), u"IMG_1.heic"_s);
        QCOMPARE(Outgoing::nameFor(u"IMG_1.heic"_s, u"image/jpeg"_s, &taken), u"IMG_1.jpg"_s);
        QCOMPARE(Outgoing::nameFor(u"IMG_1.JPG"_s, u"image/jpeg"_s, &taken), u"IMG_1 (2).JPG"_s);
        QCOMPARE(Outgoing::nameFor(u"img_1.jpeg"_s, u"image/jpeg"_s, &taken), u"img_1.jpeg"_s);
        QCOMPARE(Outgoing::nameFor(u"Sea 1.5.png"_s, u"image/png"_s, &taken), u"Sea 1.5.png"_s);
    }

    void howTheCopyIsDoing()
    {
        const auto copying = state(R"({"state": "copying", "files": 3, "bytes": 5000000000, "file": "Trip/a.jpg", "last": null, "folder": "Libraries/anna",
            "question": null, "error": null, "problems": [{"file": "Trip/b?.jpg", "why": "a name the player cannot take"}]})");
        QCOMPARE(copying.state, CopyState::Copying);
        QCOMPARE(copying.files, 3);
        QCOMPARE(copying.bytes, 5'000'000'000);
        QCOMPARE(copying.folder, u"Libraries/anna"_s);
        QVERIFY(!copying.last.isValid());
        QCOMPARE(copying.problems.size(), 1);
        QCOMPARE(copying.question, CopyState::None);
        const auto gone = state(R"({"state": "waiting", "question": {"kind": "gone", "files": 38, "of": 40}, "last": 1798539222})");
        QCOMPARE(gone.state, CopyState::Waiting);
        QCOMPARE(gone.question, CopyState::Gone);
        QCOMPARE(gone.gone, 38);
        QCOMPARE(gone.of, 40);
        QCOMPARE(gone.last.toSecsSinceEpoch(), 1798539222);
        QCOMPARE(state(R"({"state": "waiting", "question": {"kind": "taken"}})").question, CopyState::Taken);
        QCOMPARE(state(R"({"state": "something new"})").state, CopyState::Off);
    }
};

QTEST_GUILESS_MAIN(FilesTest)

#include "filestest.moc"
