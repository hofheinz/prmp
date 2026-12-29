#include "types.h"

#include <QDateTime>
#include <QJsonArray>
#include <QLocale>

namespace
{
std::optional<QString> optional(const QJsonValue &v)
{
    return v.isString() ? std::optional(v.toString()) : std::nullopt;
}

std::optional<Photo> optionalPhoto(const QJsonValue &v, Side side)
{
    return v.isObject() ? std::optional(Photo::of(v.toObject(), side)) : std::nullopt;
}
}

Photo Photo::of(const QJsonObject &o, Side side)
{
    Photo p;
    p.side = side;
    p.file = o[u"file"].toString();
    p.width = o[u"width"].toInt();
    p.height = o[u"height"].toInt();
    p.taken = o[u"taken"].toString();
    p.version = o[u"version"].toString();
    p.rotate = o[u"rotate"].toInt();
    p.crop = Crop::of(o[u"crop"].toArray());
    p.caption = o[u"caption"].toString().trimmed();
    const auto state = o[u"state"].toString();
    p.state = state == u"changed" ? Changed : state == u"missing" ? Missing : Ok;
    return p;
}

QString Photo::name() const
{
    return file.section(u'/', -1);
}

QString Photo::folder() const
{
    return file.contains(u'/') ? file.section(u'/', 0, -2) : QString();
}

QString Photo::title() const
{
    return caption.isEmpty() ? name() : caption;
}

Photo Photo::plain() const
{
    Photo p = *this;
    p.rotate = 0;
    p.crop = {};
    return p;
}

double Photo::aspect() const
{
    return width > 0 && height > 0 ? double(width) / height : 1.5;
}

QString Photo::key() const
{
    return (side == Side::Own ? u"|" : u"") + file + u'|' + version + u'|' + QString::number(rotate) + u'|' + crop.text();
}

Album Album::of(const QJsonObject &o, Side side)
{
    Album a;
    a.id = o[u"id"].toString();
    a.library = o[u"library"].toString();
    a.title = o[u"title"].toString();
    a.version = o[u"version"].toInteger();
    a.photos = o[u"photos"].toInt();
    a.missing = o[u"missing"].toInt();
    a.changed = o[u"changed"].toInt();
    a.folder = optional(o[u"folder"]);
    a.fresh = o[u"new"].toInt();
    a.cover = optionalPhoto(o[u"cover"], side);
    return a;
}

QList<Folder> Folder::all(const QJsonArray &a, Side side)
{
    QList<Folder> all;
    for (const auto &f : a) {
        all.append(of(f.toObject(), side));
    }
    return all;
}

Folder Folder::of(const QJsonObject &o, Side side)
{
    Folder f;
    f.path = o[u"folder"].toString();
    f.name = o[u"name"].toString();
    f.photos = o[u"photos"].toInt();
    f.folders = o[u"folders"].toInt();
    f.cover = optionalPhoto(o[u"cover"], side);
    return f;
}

QList<Sender> Sender::all(const QJsonArray &a)
{
    QList<Sender> all;
    for (const auto &o : a) {
        all.append({o[u"name"].toString(), o[u"photos"].toInt(), o[u"library"].toString()});
    }
    return all;
}

ShowSettings ShowSettings::of(const QJsonObject &o)
{
    ShowSettings s;
    s.seconds = o[u"seconds"].toInt(s.seconds);
    s.fade = o[u"fade"].toBool(s.fade);
    s.captions = o[u"captions"].toBool(s.captions);
    s.shuffle = o[u"shuffle"].toBool(s.shuffle);
    s.order = o[u"order"].toString();
    return s;
}

Show Show::of(const QJsonObject &o)
{
    Show s;
    s.title = o[u"title"].toString();
    s.album = optional(o[u"album"]);
    s.folder = optional(o[u"folder"]);
    s.index = o[u"index"].toInt();
    s.count = o[u"count"].toInt();
    s.paused = o[u"paused"].toBool();
    s.shuffle = o[u"shuffle"].toBool();
    s.photo = optionalPhoto(o[u"photo"], Side::Player);
    return s;
}

QList<Photo> photosOf(const QJsonValue &v, Side side)
{
    QList<Photo> all;
    const auto list = v.toArray();
    all.reserve(list.size());
    for (const auto &p : list) {
        all.append(Photo::of(p.toObject(), side));
    }
    return all;
}

QString dateText(const QString &taken)
{
    const auto t = QDateTime::fromString(taken, Qt::ISODate);
    if (!t.isValid()) {
        return {};
    }
    const QLocale l;
    return l.toString(t.date(), QLocale::LongFormat) + u", " + l.toString(t.time(), QLocale::ShortFormat);
}
