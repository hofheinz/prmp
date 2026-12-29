// The firewall of this computer, which may keep phones out: whether one runs,
// and to let phones in. The package brings a rule for it
// (desktop/data/prmp-photos.ufw and prmp-photos-firewalld.xml).

#pragma once

#include <QObject>

#include <functional>

class Firewall : public QObject
{
    Q_OBJECT

public:
    explicit Firewall(QObject *parent = nullptr);

    /// The one that runs, as people know it; empty: none that is known here.
    QString name() const;
    /// Let phones in, from now on: KDE asks for the password. `then` gets why
    /// not; empty: done, or the user did not want it.
    void letIn(std::function<void(const QString &why)> then);

private:
    void run(QList<QStringList> commands, std::function<void(const QString &why)> then);
};
