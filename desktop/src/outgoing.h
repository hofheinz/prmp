// Photos for other programs, by way of the clipboard: their files, which can
// be pasted into a folder or an e-mail, and a single photo also as a picture,
// for a document or a picture editor.

#pragma once

#include "types.h"

#include <QObject>
#include <QPointer>
#include <QSet>
#include <QTimer>
#include <QUrl>

class Player;
class QNetworkReply;

/// Copies photos as they are shown: with an album's turning and cropping.
/// Deleting it stops it, and leaves the clipboard as it was.
class Outgoing : public QObject
{
    Q_OBJECT

public:
    /// `library`: the folder with the photos, if it is on this computer;
    /// `folders`: folders in it that are copied with them.
    Outgoing(Player *from, const QString &library, const QList<Photo> &photos, const QStringList &folders, QObject *parent);
    ~Outgoing() override;

    /// What the file of a photo is called that is of this kind
    /// (`image/jpeg`), unlike those in `taken`, which it joins.
    static QString nameFor(const QString &photo, const QString &type, QSet<QString> *taken);

Q_SIGNALS:
    /// It takes a while: so many of all photos are there.
    void progress(int done, int all);
    /// It is over; `error`: why nothing was copied, else empty.
    void finished(const QString &error);

private:
    void next();
    void fetch(const Photo &photo);
    void picture(const Photo &photo);
    /// `jpeg`: the picture of a single photo.
    void copy(const QByteArray &jpeg = {});
    void end(const QString &error = {});
    /// A new folder for what does not have a file of its own here.
    bool makeFolder();

    Player *const m_from;
    const QString m_library;
    const QList<Photo> m_photos;
    QList<QUrl> m_urls;
    QString m_folder;
    QSet<QString> m_names;
    QPointer<QNetworkReply> m_reply;
    QTimer m_soon;
    int m_done = 0;
    bool m_slow = false;
};
