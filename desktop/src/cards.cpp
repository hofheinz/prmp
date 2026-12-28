#include "cards.h"

#include <KLocalizedString>

#include <Solid/Device>
#include <Solid/DeviceNotifier>
#include <Solid/OpticalDrive>
#include <Solid/StorageAccess>
#include <Solid/StorageDrive>
#include <Solid/StorageVolume>

#include <QFileInfo>
#include <QTimer>

namespace
{
/// Whether a device is a volume with files on a drive that can be taken out.
bool isCard(const Solid::Device &d)
{
    const auto *access = d.as<Solid::StorageAccess>();
    const auto *volume = d.as<Solid::StorageVolume>();
    if (!access || !volume || access->isIgnored() || volume->isIgnored() || volume->usage() != Solid::StorageVolume::FileSystem) {
        return false;
    }
    for (auto up = d; up.isValid(); up = up.parent()) {
        if (const auto *drive = up.as<Solid::StorageDrive>()) {
            return !up.is<Solid::OpticalDrive>() && (drive->isRemovable() || drive->isHotpluggable());
        }
    }
    return false;
}

QList<Solid::Device> devices()
{
    auto all = Solid::Device::listFromType(Solid::DeviceInterface::StorageAccess);
    all.removeIf([](const Solid::Device &d) {
        return !isCard(d);
    });
    return all;
}

/// Call `then` once a volume was mounted or let go of, or could not be.
void waitFor(const Solid::Device &d,
             QObject *who,
             void (Solid::StorageAccess::*done)(Solid::ErrorType, QVariant, const QString &),
             const std::function<void(const QString &why)> &then)
{
    const auto *access = d.as<Solid::StorageAccess>();
    auto *once = new QObject(who);
    // What answers lives only as long as the device is held.
    const auto over = [once, then, keep = d](const QString &why) {
        once->disconnect();
        const auto call = then;
        once->deleteLater();
        call(why);
    };
    QObject::connect(access, done, once, [over](Solid::ErrorType, const QVariant &said) {
        const auto text = said.toString();
        over(text.isEmpty() ? i18nc("@info", "The drive did not do this.") : text);
    });
    QObject::connect(access, &Solid::StorageAccess::accessibilityChanged, once, [over] {
        over({});
    });
}
}

Cards::Cards(QObject *parent)
    : QObject(parent)
{
    // A card reader may name several devices one after the other.
    auto *soon = new QTimer(this);
    soon->setSingleShot(true);
    soon->setInterval(200);
    connect(soon, &QTimer::timeout, this, &Cards::changed);
    const auto *n = Solid::DeviceNotifier::instance();
    connect(n, &Solid::DeviceNotifier::deviceAdded, soon, qOverload<>(&QTimer::start));
    connect(n, &Solid::DeviceNotifier::deviceRemoved, soon, qOverload<>(&QTimer::start));
}

QList<Card> Cards::all() const
{
    QList<Card> out;
    const auto all = devices();
    for (const auto &d : all) {
        const auto name = d.displayName();
        out.append({d.udi(), name.isEmpty() ? d.description() : name, d.icon()});
    }
    return out;
}

void Cards::open(const QString &udi, QObject *who, std::function<void(const QString &, const QString &)> then)
{
    Solid::Device d(udi);
    auto *access = d.as<Solid::StorageAccess>();
    if (!access) {
        then({}, i18nc("@info", "The drive is not there any more."));
        return;
    }
    if (access->isAccessible()) {
        then(access->filePath(), {});
        return;
    }
    waitFor(d, who, &Solid::StorageAccess::setupDone, [=](const QString &why) {
        // Someone else may have mounted it at the same time.
        const bool there = access->isAccessible();
        then(there ? access->filePath() : QString(), there ? QString() : why);
    });
    access->setup();
}

void Cards::eject(const QString &udi, QObject *who, std::function<void(const QString &)> then)
{
    Solid::Device d(udi);
    auto *access = d.as<Solid::StorageAccess>();
    if (!access || !access->isAccessible()) {
        then({});
        return;
    }
    waitFor(d, who, &Solid::StorageAccess::teardownDone, [=](const QString &why) {
        then(access->isAccessible() ? why : QString());
    });
    access->teardown();
}

QString Cards::cardOf(const QString &path)
{
    const auto here = QFileInfo(path).canonicalFilePath();
    const auto all = devices();
    for (const auto &d : all) {
        const auto *access = d.as<Solid::StorageAccess>();
        const auto root = access->isAccessible() ? access->filePath() : QString();
        if (!root.isEmpty() && (here == root || here.startsWith(root + u'/'))) {
            return d.udi();
        }
    }
    return {};
}
