#include "firewall.h"

#include <KLocalizedString>

#include <QDBusConnection>
#include <QDBusConnectionInterface>
#include <QFile>
#include <QProcess>

using namespace Qt::StringLiterals;

namespace
{
/// What the package calls its rule, for either.
constexpr auto Rule = "prmp-photos"_L1;

bool hasUfw()
{
    // Anyone may read this; `ufw status` only root.
    QFile f(u"/etc/ufw/ufw.conf"_s);
    if (!f.open(QFile::ReadOnly | QFile::Text)) {
        return false;
    }
    const auto lines = f.readAll().split('\n');
    return std::ranges::any_of(lines, [](const QByteArray &l) {
        return l.simplified().replace(' ', "").toLower() == "enabled=yes";
    });
}

bool hasFirewalld()
{
    const auto *bus = QDBusConnection::systemBus().interface();
    return bus && bus->isServiceRegistered(u"org.fedoraproject.FirewallD1"_s);
}
}

Firewall::Firewall(QObject *parent)
    : QObject(parent)
{
}

QString Firewall::name() const
{
    return hasUfw() ? u"ufw"_s : hasFirewalld() ? u"firewalld"_s : QString();
}

void Firewall::letIn(std::function<void(const QString &)> then)
{
    if (hasUfw()) {
        run({{u"pkexec"_s, u"ufw"_s, u"allow"_s, Rule}}, std::move(then));
    } else {
        // Now, and from the next start on. (It asks for the password itself.)
        run({{u"firewall-cmd"_s, u"--add-service=%1"_s.arg(Rule)}, {u"firewall-cmd"_s, u"--permanent"_s, u"--add-service=%1"_s.arg(Rule)}}, std::move(then));
    }
}

void Firewall::run(QList<QStringList> commands, std::function<void(const QString &)> then)
{
    if (commands.isEmpty()) {
        then({});
        return;
    }
    auto command = commands.takeFirst();
    const auto program = command.takeFirst();
    const auto byHand = i18nc("@info %1: a command", "The firewall could not be changed from here. In a terminal, this does it: %1", hasUfw() ? u"sudo ufw allow prmp-photos"_s : u"firewall-cmd --permanent --add-service=prmp-photos"_s);
    auto *p = new QProcess(this);
    connect(p, &QProcess::errorOccurred, this, [p, then, byHand](QProcess::ProcessError e) {
        if (e == QProcess::FailedToStart) {
            p->deleteLater();
            then(byHand);
        }
    });
    connect(p, &QProcess::finished, this, [=, this](int code, QProcess::ExitStatus status) {
        p->deleteLater();
        if (status == QProcess::NormalExit && code == 0) {
            run(commands, then);
        } else {
            // 126 and 127 are those of pkexec: not allowed.
            qWarning("%s: %s", qPrintable(program), p->readAllStandardError().trimmed().constData());
            then(byHand);
        }
    });
    p->start(program, command);
}
