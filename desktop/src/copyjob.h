// Copying files into a library: the user's own or the player's.

#pragma once

#include "cardfiles.h"

#include <KJob>

#include <QElapsedTimer>
#include <QHash>
#include <QMap>
#include <QPointer>
#include <QSet>

class Player;
class QNetworkReply;
struct Answer;

class CopyJob : public KJob
{
    Q_OBJECT

public:
    /// Into `folder` within the one for uploads; `monthly`: there, into one
    /// for each month.
    /// `from`: where they come from, for a person.
    CopyJob(Player *player, const QList<CardFile> &files, const QString &folder, bool monthly, const QString &from, QObject *parent);

    void start() override;

    struct Failure {
        QString path;
        QString why;
    };

    /// Where the photos are in the library, in their order; those that were
    /// there already, too.
    QStringList photos() const
    {
        return m_photos.values();
    }
    /// The files here that are in the library now.
    const QSet<QString> &there() const
    {
        return m_there;
    }
    /// How many files are there now that were not before.
    int copied() const
    {
        return m_copied;
    }
    int done() const
    {
        return m_done;
    }
    int total() const
    {
        return m_files.size();
    }
    const QList<Failure> &failures() const
    {
        return m_failures;
    }
    /// The size of all files.
    static qint64 bytes(const QList<CardFile> &files);

protected:
    bool doKill() override;

private:
    void next();
    void send(int file, const QString &sha256);
    void came(int file, const Answer &a);
    void failed(int file, const QString &why);
    void finish(int file);
    void progress();
    void stop();

    Player *m_player;
    QList<CardFile> m_files;
    QString m_folder;
    bool m_monthly;
    QString m_from;
    /// The next one to be sent.
    int m_next = 0;
    int m_done = 0;
    qint64 m_doneBytes = 0;
    struct Sent {
        QPointer<QNetworkReply> reply;
        qint64 bytes = 0;
    };
    /// Those on their way.
    QHash<int, Sent> m_now;
    /// By the place of the file here.
    QMap<int, QString> m_photos;
    QSet<QString> m_there;
    int m_copied = 0;
    QList<Failure> m_failures;
    bool m_over = false;
};
