package io.github.hofheinz.prmp

import io.github.hofheinz.prmp.api.ApiClient
import io.github.hofheinz.prmp.api.ApiJson
import io.github.hofheinz.prmp.api.Photo
import io.github.hofheinz.prmp.api.PhotoAlbum
import io.github.hofheinz.prmp.api.PhotoAlbumDetail
import io.github.hofheinz.prmp.api.PhotoAlbumList
import io.github.hofheinz.prmp.api.PhotoFolder
import io.github.hofheinz.prmp.api.PhotoLibrary
import io.github.hofheinz.prmp.api.PhotoLibraryList
import io.github.hofheinz.prmp.api.PhotosInfo
import io.github.hofheinz.prmp.api.PlayerStatus
import io.github.hofheinz.prmp.data.ComputerLink
import io.github.hofheinz.prmp.data.HandoverSince
import io.github.hofheinz.prmp.data.LocalNetwork
import io.github.hofheinz.prmp.data.PhonePhoto
import io.github.hofheinz.prmp.data.PhotoAccess
import io.github.hofheinz.prmp.data.ServerConfig
import io.github.hofheinz.prmp.data.Token
import io.github.hofheinz.prmp.data.UploadMark
import io.github.hofheinz.prmp.data.UploadSettings
import io.github.hofheinz.prmp.data.fingerprint
import io.github.hofheinz.prmp.data.isCameraFolder
import io.github.hofheinz.prmp.data.phoneFolders
import io.github.hofheinz.prmp.data.photosToUpload
import io.github.hofheinz.prmp.data.takenText
import io.github.hofheinz.prmp.ui.photos.MyLibrary
import io.github.hofheinz.prmp.ui.photos.byLibrary
import io.github.hofheinz.prmp.ui.photos.ours
import io.github.hofheinz.prmp.ui.photos.takenAt
import java.time.LocalDateTime
import java.time.ZoneId
import okhttp3.HttpUrl
import org.junit.Assert.assertEquals
import org.junit.Assert.assertFalse
import org.junit.Assert.assertNotNull
import org.junit.Assert.assertNull
import org.junit.Assert.assertTrue
import org.junit.Test

/** Photos: what the player says of them (docs/API.md), and which ones of this device go to it. */
class PhotosTest {
    @Test
    fun albumsAreShownByWhoseTheyAre() {
        val all = ApiJson.decodeFromString(
            PhotoAlbumList.serializer(),
            """{"albums": [{"id": "Holiday", "library": null, "title": "Holiday"}, {"id": "ben:Kassel", "library": "ben", "title": "Kassel"},
                {"id": "Anna:Berlin", "library": "Anna", "title": "Berlin"}, {"id": "Winter", "title": "Winter"}, {"id": "Anna:Frankfurt", "library": "Anna", "title": "Frankfurt"}]}""",
        ).albums
        fun shown(albums: List<PhotoAlbum>) = byLibrary(albums).map { (library, of) -> library to of.map { it.title } }
        assertEquals(listOf(null to listOf("Holiday", "Winter"), "Anna" to listOf("Berlin", "Frankfurt"), "ben" to listOf("Kassel")), shown(all))
        // A player from before 1.5 does not say which can be changed: those for everyone.
        assertEquals(listOf("Holiday", "Winter"), all.filter { it.ours }.map { it.id })
        // On a device of Ben's, his come first.
        val his = all.map { it.copy(changeable = it.library != "Anna") }
        assertEquals(listOf("ben" to listOf("Kassel"), null to listOf("Holiday", "Winter"), "Anna" to listOf("Berlin", "Frankfurt")), shown(his))
        assertEquals(listOf("Holiday", "ben:Kassel", "Winter"), his.filter { it.ours }.map { it.id })
        assertTrue(byLibrary(emptyList()).isEmpty())
    }

    @Test
    fun readsTheLibraries() {
        val all = ApiJson.decodeFromString(
            PhotoLibraryList.serializer(),
            """{"libraries": [{"name": "anna", "device": "laptop", "complete": 1782000000, "folder": "Libraries/anna", "photos": 1234, "albums": 5},
                {"name": "ben", "device": "desk", "complete": 0, "folder": "Libraries/ben", "photos": 0, "albums": 0, "changed": 2, "yours": true}], "free": 5000000000}""",
        ).libraries
        val ben = PhotoLibrary("ben", "desk", folder = "Libraries/ben", changed = 2, yours = true)
        assertEquals(listOf(PhotoLibrary("anna", "laptop", 1782000000, "Libraries/anna", 1234, 5), ben), all)

        // An album of Ben's can have his photos, and those that wait for a computer.
        val his = MyLibrary.of(all, PhotosInfo(uploads = "Uploads"))!!
        assertEquals(ben, his.library)
        assertTrue(his.canHave(listOf("Libraries/ben/2026/a.jpg", "Uploads/phone/2026-07/b.jpg")))
        assertFalse(his.canHave(listOf("Libraries/ben/2026/a.jpg", "Libraries/anna/c.jpg")))
        assertFalse(his.canHave(listOf("Libraries/benedict/a.jpg")))
        assertFalse(MyLibrary(ben, null).canHave(listOf("Uploads/phone/2026-07/b.jpg")))
        assertNull(MyLibrary.of(all.take(1), PhotosInfo()))
    }

    @Test
    fun readsAnAlbum() {
        val d = ApiJson.decodeFromString(
            PhotoAlbumDetail.serializer(),
            """{"album": {"id": "Sommer & Meer", "title": "Sommer & Meer", "version": 4503599627370497, "modified": 1782000000, "photos": 3, "missing": 1,
                "changed": 1, "folder": "2026/Kassel", "new": 1, "cover": {"file": "2026/Kassel/a.jpg", "width": 4000, "height": 3000, "taken": null, "version": "a1"}},
                "photos": [
                {"index": 0, "file": "2026/Kassel/a.jpg", "width": 4000, "height": 3000, "taken": "2026-07-12T12:39:10", "version": "a1", "rotate": 90,
                 "crop": [0.1, 0, 1, 0.5], "caption": "Am Wasser", "state": "ok"},
                {"index": 1, "file": "2026/b.heic", "width": 100, "height": 50, "taken": null, "version": "b2", "rotate": 0, "crop": null, "caption": "", "state": "changed"},
                {"index": 2, "file": "c.jpg", "width": null, "height": null, "taken": null, "version": null, "rotate": 180, "crop": null, "caption": "", "state": "missing"}],
                "new": [{"file": "2026/Kassel/d.jpg", "width": 1, "height": 1, "taken": null, "version": "d"}]}""",
        )
        assertEquals(4503599627370497, d.album.version)
        assertEquals("2026/Kassel", d.album.folder)
        assertEquals(1, d.new.size)
        val (a, b, c) = d.photos
        assertEquals(listOf(0.1f, 0f, 1f, 0.5f), a.crop)
        assertEquals(90, a.rotate)
        assertEquals("a.jpg" to "2026/Kassel", a.name to a.folder)
        assertEquals(LocalDateTime.of(2026, 7, 12, 12, 39, 10), takenAt(a.taken))
        assertFalse(a.changed || a.missing)
        assertTrue(b.changed)
        assertTrue(c.missing)
        assertEquals("", c.folder)
        assertNull(takenAt("yesterday"))
    }

    @Test
    fun readsTheLibrary() {
        val i = ApiJson.decodeFromString(
            PhotosInfo.serializer(),
            """{"settings": {"seconds": 12, "fade": false, "captions": true, "shuffle": true, "order": "name"}, "photos": 1200, "loose": 80,
                "unreadable": [{"file": "x.jpg", "why": "no picture"}], "unreadable_albums": [{"id": "y", "why": "line 3"}],
                "scan": {"scanning": false, "last": {"at": 1782000000, "seen": 1200}}}""",
        )
        assertEquals(12, i.settings.seconds)
        assertEquals("name", i.settings.order)
        assertEquals("x.jpg", i.unreadable.single().file)
        assertEquals("y", i.unreadableAlbums.single().id)
        val f = ApiJson.decodeFromString(
            PhotoFolder.serializer(),
            """{"folder": "2026", "folders": [{"folder": "2026/Kassel", "name": "Kassel", "photos": 30, "cover": null}], "photos": []}""",
        )
        assertEquals("Kassel", f.folders.single().name)
    }

    @Test
    fun knowsTheSlideshow() {
        val s = ApiJson.decodeFromString(
            PlayerStatus.serializer(),
            """{"type": "status", "seq": 1, "state": "stopped", "overlay": {"kind": "photos", "title": "Kassel", "album": null, "folder": "2026/Kassel",
                "index": 11, "count": 48, "paused": true, "shuffle": false, "photo": {"file": "2026/Kassel/a.jpg", "width": 1, "height": 1, "taken": null, "version": "v"}}}""",
        )
        val show = s.slideshow
        assertNotNull(show)
        assertEquals(listOf(11, 48), listOf(show!!.index, show.count))
        assertTrue(show.paused)
        assertEquals("2026/Kassel/a.jpg", show.photo?.file)
        assertNull(s.infoPage)
        assertNull(s.teletext)
    }

    @Test
    fun asksForAPictureAsTheAlbumShowsIt() {
        val api = ApiClient(ServerConfig("192.0.2.1", 7710, "00", Token("t"), deviceId = 1, role = "admin", id = 1))
        val photo = Photo("Straße/a & b.jpg", version = "v1", rotate = 90, crop = listOf(0f, 0.25f, 1f, 0.75f))
        val u = HttpUrl.Builder().scheme("https").host("x").build().resolve(api.photoUrl(photo, 240))!!
        assertEquals("Straße/a & b.jpg", u.queryParameter("file"))
        assertEquals(listOf("240", "90", "0.0,0.25,1.0,0.75", "v1"), listOf("size", "rotate", "crop", "version").map(u::queryParameter))
        // The photo as it is.
        val plain = HttpUrl.Builder().scheme("https").host("x").build().resolve(api.photoUrl(photo, 1080, rotate = 0, crop = null))!!
        assertNull(plain.queryParameter("rotate"))
        assertNull(plain.queryParameter("crop"))
    }

    private fun photo(id: Long, added: Long = 100 + id, path: String = "DCIM/Camera/", size: Long = 1000) = PhonePhoto(id, "$id.jpg", path, added, added, size)

    @Test
    fun uploadsWhatIsNewInTheFolders() {
        val all = listOf(photo(1), photo(2), photo(3, path = "Pictures/Screenshots/"), photo(4), photo(5, path = "DCIM/Screenshots/"), photo(6, size = 400L * 1024 * 1024))
        val on = UploadSettings(on = true, since = 0)
        // The camera's, latest first; not what is too large for the player.
        assertEquals(listOf(4L, 2L, 1L), photosToUpload(all, on, emptyMap()).map { it.id })
        assertEquals(listOf(4L), photosToUpload(all, on.copy(since = 103), emptyMap()).map { it.id })
        assertEquals(listOf(3L), photosToUpload(all, on.copy(folders = setOf("Pictures/Screenshots/")), emptyMap()).map { it.id })
        assertEquals(emptyList<Long>(), photosToUpload(all, on.copy(folders = emptySet()), emptyMap()).map { it.id })
        // What is there already is left out, unless it changed since.
        val done = mapOf(4L to UploadMark(104, 1000), 2L to UploadMark(90, 1000))
        assertEquals(listOf(2L, 1L), photosToUpload(all, on, done).map { it.id })
    }

    @Test
    fun asksForWhatEachAndroidKnows() {
        fun asked(sdk: Int) = PhotoAccess.permissions(sdk).map { it.substringAfterLast('.') }
        assertEquals(listOf("READ_EXTERNAL_STORAGE", "ACCESS_MEDIA_LOCATION"), asked(29))
        assertEquals(listOf("READ_EXTERNAL_STORAGE", "ACCESS_MEDIA_LOCATION"), asked(32))
        assertEquals(listOf("READ_MEDIA_IMAGES", "ACCESS_MEDIA_LOCATION"), asked(33))
        assertEquals(listOf("READ_MEDIA_IMAGES", "READ_MEDIA_VISUAL_USER_SELECTED", "ACCESS_MEDIA_LOCATION"), asked(34))
        assertEquals(asked(34), asked(37))
    }

    @Test
    fun knowsTheCamerasFolders() {
        assertTrue(isCameraFolder("DCIM/Camera/"))
        assertTrue(isCameraFolder("DCIM/100ANDRO/"))
        assertFalse(isCameraFolder("DCIM/Screenshots/"))
        assertFalse(isCameraFolder("Pictures/Messenger/"))
        val folders = phoneFolders(listOf(photo(1), photo(2), photo(3, path = "Pictures/Messenger/")))
        assertEquals(listOf("Camera" to 2, "Messenger" to 1), folders.map { it.name to it.photos })
    }

    @Test
    fun knowsPhotosByTheirSizeAndTheirBeginning() {
        // As the player makes them (prmp-photos, `fingerprint`).
        assertEquals("7-e5a5555d73bc0e1568d65563abf327bd", fingerprint(7, "photo 1".byteInputStream()))
        val long = ByteArray(200_000) { (it % 251).toByte() }
        assertEquals("200000-4b640d85ab3ba30fd02c9fc9db4a8928", fingerprint(200_000, long.inputStream()))
        // What comes after the first 64 KiB does not count, but the size.
        assertEquals(fingerprint(200_000, long.inputStream()), fingerprint(200_000, long.copyOf(65_536).inputStream()))
        // Read in small pieces, as a stream may give them.
        val slow = object : java.io.FilterInputStream(long.inputStream()) {
            override fun read(b: ByteArray, off: Int, len: Int) = super.read(b, off, minOf(len, 1000))
        }
        assertEquals("200000-4b640d85ab3ba30fd02c9fc9db4a8928", fingerprint(200_000, slow))
    }

    @Test
    fun readsTheCodeOfAComputer() {
        val fp = "ab".repeat(32)
        val key = "0123456789abcdef".repeat(2)
        fun link(h: String? = "192.168.2.20,10.0.0.5", p: String? = "7444", f: String? = fp, k: String? = key, n: String? = "anna") =
            ComputerLink.fromParts(h, p, f, k, n)
        assertEquals(ComputerLink(listOf("192.168.2.20", "10.0.0.5"), 7444, fp, key, "anna"), link())
        assertEquals(listOf("fd00::1"), link(h = " fd00::1 ,, ")!!.hosts)
        // Each part is needed, and what is no name does not pass for one.
        for (l in listOf(link(h = ","), link(h = null), link(p = "0"), link(p = "x"), link(f = "ab"), link(k = "short"), link(k = null), link(n = " \n"))) assertNull(l)
        assertEquals("anna and ben", link(n = "anna\u202e\n and ben")!!.name)
    }

    @Test
    fun knowsWhatIsNearby() {
        fun a(text: String) = java.net.InetAddress.getByName(text)
        assertTrue(LocalNetwork.within(a("192.168.43.17"), a("192.168.43.1"), 24))
        assertFalse(LocalNetwork.within(a("192.168.44.17"), a("192.168.43.1"), 24))
        assertTrue(LocalNetwork.within(a("172.20.10.2"), a("172.20.10.14"), 28))
        assertFalse(LocalNetwork.within(a("172.20.10.17"), a("172.20.10.14"), 28))
        assertTrue(LocalNetwork.within(a("2001:db8::2"), a("2001:db8::1"), 64))
        assertFalse(LocalNetwork.within(a("192.168.43.17"), a("2001:db8::1"), 24))
        // One address alone, or everything, is no neighbourhood.
        assertFalse(LocalNetwork.within(a("100.64.0.1"), a("100.64.0.1"), 32))
        assertFalse(LocalNetwork.within(a("203.0.113.7"), a("192.168.43.1"), 0))
        for (h in listOf("10.1.2.3", "172.31.0.9", "192.168.2.20", "fd12::5")) assertTrue(h, LocalNetwork.isPrivate(a(h)))
        for (h in listOf("203.0.113.7", "172.32.0.1", "2001:db8::1")) assertFalse(h, LocalNetwork.isPrivate(a(h)))
    }

    @Test
    fun countsBackToTheDayFromWhichOnPhotosGo() {
        val zone = ZoneId.of("Europe/Berlin")
        val today = java.time.LocalDate.of(2026, 7, 12)
        fun day(d: Int, m: Int = 7) = java.time.LocalDate.of(2026, m, d).atStartOfDay(zone).toEpochSecond()
        assertEquals(day(12), HandoverSince.TODAY.seconds(null, today, zone))
        assertEquals(day(6), HandoverSince.WEEK.seconds(null, today, zone))
        assertEquals(day(13, 6), HandoverSince.MONTH.seconds(null, today, zone))
        assertEquals(42L, HandoverSince.UPLOAD.seconds(42, today, zone))
        assertEquals("without a day set for uploading: a month", day(13, 6), HandoverSince.UPLOAD.seconds(null, today, zone))
        assertEquals(0L, HandoverSince.EVER.seconds(42, today, zone))
    }

    @Test
    fun saysWhenAPhotoWasTakenByThisDevicesClock() {
        assertEquals("2026-07-12T12:39:10", takenText(1783852750000, ZoneId.of("Europe/Berlin")))
        assertNull(takenText(null))
    }
}
