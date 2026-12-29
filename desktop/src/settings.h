// What the program keeps: which player it is paired with, and how it looks.

#pragma once

#include <QString>
#include <QStringList>

#include <optional>

/// A player, and this computer's pairing with it; or the photo service of this
/// computer.
struct Pairing {
    QString host;
    int port = 7443;
    /// Of its certificate (SHA-256): 64 hex digits.
    QString fingerprint;
    QString token;
    /// The photo service: without TLS, as nothing leaves the computer.
    bool local = false;

    bool operator==(const Pairing &) const = default;
    bool valid() const
    {
        return !host.isEmpty() && !token.isEmpty();
    }
};

namespace Settings
{
Pairing pairing();
/// Keep a pairing; an empty one: this computer is not paired any more.
void setPairing(const Pairing &p);

/// Whether the user was asked for a library of their own, and how all this
/// works was explained.
bool introduced();
void setIntroduced();

/// Devices that send photos to the player and are not the user's, as they
/// said.
QStringList strangers();
void setStrangers(const QStringList &names);

/// Whether the firewall of this computer was told to let phones in, or one
/// came through.
bool phonesGetIn();
void setPhonesGetIn();

/// Whether the tutorials were offered.
bool tutorialsOffered();
void setTutorialsOffered();
/// Those gone through to their end.
QStringList tutorialsDone();
void setTutorialDone(const QString &id);

/// The size of the pictures in the overview, in pixels.
int tileSize();
void setTileSize(int size);

/// Whether photos can be turned and cropped in albums: for that album alone.
bool editInAlbums();
void setEditInAlbums(bool on);
/// Whether they can be in folders, where that changes their files; nothing:
/// the user was not asked yet.
std::optional<bool> editInFolders();
void setEditInFolders(bool on);

/// Whether films and raw files are copied, too.
bool copyOthers();
void setCopyOthers(bool on);

/// The folder for copied photos within that for uploads, unless another is
/// chosen: as the user is called, if none is set.
QString copyFolder();
QString userName();
void setCopyFolder(const QString &name);
/// Whether there is one for each month in it.
bool copyMonthly();
void setCopyMonthly(bool on);

/// Bring a file of an earlier version of the program to this one's format.
void migrate();
}
