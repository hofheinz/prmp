#include "settings.h"

#include <KConfigGroup>
#include <kconfig_version.h>
#include <KSharedConfig>
#include <KUser>

#include <QFile>
#include <QStandardPaths>

namespace
{
/// The version of the file's format.
constexpr int Version = 1;

KConfigGroup section(const char *name)
{
    return KSharedConfig::openConfig()->group(QString::fromLatin1(name));
}

/// Write the file now.
void write()
{
#if KCONFIG_VERSION >= QT_VERSION_CHECK(6, 33, 0)
    KSharedConfig::openConfig()->syncNow();
#else
    KSharedConfig::openConfig()->sync();
#endif
}
}

namespace Settings
{
Pairing pairing()
{
    const auto g = section("Player");
    return {g.readEntry("Host"), g.readEntry("Port", 7443), g.readEntry("Fingerprint"), g.readEntry("Token"), false};
}

void setPairing(const Pairing &p)
{
    auto g = section("Player");
    if (!p.valid()) {
        g.deleteGroup();
        write();
        return;
    }
    g.writeEntry("Host", p.host);
    g.writeEntry("Port", p.port);
    g.writeEntry("Fingerprint", p.fingerprint);
    // With the token, anyone can use the player.
    const auto config = KSharedConfig::openConfig();
    const QString file = QStandardPaths::writableLocation(QStandardPaths::GenericConfigLocation) + u'/' + config->name();
    write();
    QFile::setPermissions(file, QFile::ReadOwner | QFile::WriteOwner);
    g.writeEntry("Token", p.token);
    write();
}

bool introduced()
{
    return section("General").readEntry("Introduced", false);
}

void setIntroduced()
{
    section("General").writeEntry("Introduced", true);
    write();
}

QStringList strangers()
{
    return section("Phones").readEntry("NotMine", QStringList());
}

void setStrangers(const QStringList &names)
{
    section("Phones").writeEntry("NotMine", names);
    write();
}

bool phonesGetIn()
{
    return section("Phones").readEntry("GetIn", false);
}

void setPhonesGetIn()
{
    section("Phones").writeEntry("GetIn", true);
    write();
}

bool tutorialsOffered()
{
    return section("Tutorials").readEntry("Offered", false);
}

void setTutorialsOffered()
{
    section("Tutorials").writeEntry("Offered", true);
    write();
}

QStringList tutorialsDone()
{
    return section("Tutorials").readEntry("Done", QStringList());
}

void setTutorialDone(const QString &id)
{
    auto all = tutorialsDone();
    if (!all.contains(id)) {
        all.append(id);
        section("Tutorials").writeEntry("Done", all);
        write();
    }
}

int tileSize()
{
    return section("View").readEntry("TileSize", 170);
}

void setTileSize(int size)
{
    section("View").writeEntry("TileSize", size);
}

bool editInAlbums()
{
    return section("Editing").readEntry("InAlbums", true);
}

void setEditInAlbums(bool on)
{
    section("Editing").writeEntry("InAlbums", on);
    write();
}

std::optional<bool> editInFolders()
{
    const auto g = section("Editing");
    return g.hasKey("InFolders") ? std::optional(g.readEntry("InFolders", false)) : std::nullopt;
}

void setEditInFolders(bool on)
{
    section("Editing").writeEntry("InFolders", on);
    write();
}

bool copyOthers()
{
    return section("Copy").readEntry("FilmsAndRawFiles", true);
}

void setCopyOthers(bool on)
{
    section("Copy").writeEntry("FilmsAndRawFiles", on);
    write();
}

QString userName()
{
    return KUser().loginName();
}

QString copyFolder()
{
    const auto name = section("Copy").readEntry("Folder").trimmed();
    return name.isEmpty() ? userName() : name;
}

void setCopyFolder(const QString &name)
{
    section("Copy").writeEntry("Folder", name.trimmed());
    write();
}

bool copyMonthly()
{
    return section("Copy").readEntry("FolderPerMonth", true);
}

void setCopyMonthly(bool on)
{
    section("Copy").writeEntry("FolderPerMonth", on);
    write();
}

void migrate()
{
    auto g = section("General");
    // There is no earlier format yet.
    if (g.readEntry("Version", 0) != Version) {
        g.writeEntry("Version", Version);
    }
}
}
