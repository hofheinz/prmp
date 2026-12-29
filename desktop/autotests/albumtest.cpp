#include "pairdialog.h"
#include "photomodel.h"
#include "types.h"

#include <QJsonDocument>
#include <QSignalSpy>
#include <QTest>

using namespace Qt::StringLiterals;

namespace
{
QJsonObject json(const char *text)
{
    return QJsonDocument::fromJson(text).object();
}
}

class AlbumTest : public QObject
{
    Q_OBJECT

private Q_SLOTS:
    void newOrder()
    {
        using L = QList<int>;
        QCOMPARE(movedOrder(5, {0}, 3), (L{1, 2, 0, 3, 4}));
        QCOMPARE(movedOrder(5, {3, 4}, 0), (L{3, 4, 0, 1, 2}));
        QCOMPARE(movedOrder(5, {1, 3}, 5), (L{0, 2, 4, 1, 3}));
        // Dropped where it is.
        QCOMPARE(movedOrder(3, {1}, 1), (L{0, 1, 2}));
        QCOMPARE(movedOrder(3, {1}, 2), (L{0, 1, 2}));
        QCOMPARE(movedOrder(4, {1, 2}, 2), (L{0, 1, 2, 3}));
    }

    void whatThePlayerSays()
    {
        const auto p = Photo::of(json(R"({"file": "Trip/a.jpg", "taken": "2026-07-12T12:39:10", "width": 4000, "height": 3000,
            "version": "v1", "rotate": 90, "crop": [0.1, 0.2, 0.7, 0.5], "caption": "Sea", "state": "changed"})"), Side::Player);
        QCOMPARE(p.name(), u"a.jpg"_s);
        QCOMPARE(p.folder(), u"Trip"_s);
        QCOMPARE(p.rotate, 90);
        QCOMPARE(p.crop.text(), u"0.1,0.2,0.7,0.5"_s);
        QCOMPARE(p.caption, u"Sea"_s);
        QVERIFY(p.state == Photo::Changed);
        const auto a = Album::of(json(R"({"id": "Our trip", "title": "Our trip", "photos": 3, "new": 2, "missing": 1, "changed": 0, "folder": "Trip", "version": 7})"));
        QCOMPARE(a.id, u"Our trip"_s);
        QCOMPARE(a.photos, 3);
        QCOMPARE(a.fresh, 2);
        QCOMPARE(a.missing, 1);
        QCOMPARE(a.version, 7);
        QCOMPARE(a.folder, u"Trip"_s);
        QVERIFY(!Album::of(json(R"({"id": "b", "title": "b", "folder": null})")).folder);
    }

    void pairingLinks()
    {
        const QString print(64, u'a');
        const QString link = u"prmp://pair?h=192.0.2.7&p=7443&fp="_s + print.toUpper() + u"&c=ABCDEFGHJK"_s;
        const auto l = PairingLink::of(u' ' + link + u'\n');
        QVERIFY(l);
        QCOMPARE(l->host, u"192.0.2.7"_s);
        QCOMPARE(l->port, 7443);
        QCOMPARE(l->fingerprint, print);
        QCOMPARE(l->code, u"ABCDEFGHJK"_s);
        // An address of IPv6, as the player writes it.
        QCOMPARE(PairingLink::of(u"prmp://pair?h=2001%3Adb8%3A%3A7&p=7443&fp="_s + print + u"&c=ABCDEFGHJK"_s)->host, u"2001:db8::7"_s);
        const auto pasted = PairingLink::of(u"192.0.2.9prmp://pair?h=192.0.2.7&p=7443&\nfp="_s + print + u"&c=ABCDEFGHJK"_s);
        QVERIFY(pasted && pasted->host == u"192.0.2.7"_s && pasted->code == u"ABCDEFGHJK"_s);
        // Not before it is typed to its end.
        for (qsizetype n = 0; n < link.size(); ++n) {
            QVERIFY(!PairingLink::of(link.first(n)));
        }
        QVERIFY(!PairingLink::of(u"192.0.2.7"_s));
        QVERIFY(!PairingLink::of(u"prmp://pair?h=a&p=7443&fp="_s + print));
        QVERIFY(!PairingLink::of(u"prmp://pair?h=a&p=7443&fp=12&c=ABCDEFGHJK"_s));
        QCOMPARE(shortFingerprint(QString(64, u'b')), u"BBBB BBBB BBBB BBBB BBBB BBBB BBBB BBBB"_s);
    }
};

QTEST_GUILESS_MAIN(AlbumTest)

#include "albumtest.moc"
