// Memory cards, sticks and other drives that can be taken out, as KDE knows
// them.

#pragma once

#include <QObject>

#include <functional>

struct Card {
    /// KDE's name for the device.
    QString udi;
    QString name;
    QString icon;
};

class Cards : public QObject
{
    Q_OBJECT

public:
    explicit Cards(QObject *parent);

    QList<Card> all() const;
    /// Make its files readable. `then` gets their folder; empty: `why` not.
    void open(const QString &udi, QObject *who, std::function<void(const QString &path, const QString &why)> then);
    /// So that it can be taken out. `then` gets why not; empty: it can.
    void eject(const QString &udi, QObject *who, std::function<void(const QString &why)> then);
    /// The card a folder is on; empty: none.
    static QString cardOf(const QString &path);

Q_SIGNALS:
    void changed();
};
