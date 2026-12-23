package io.github.ruacoronal.better

import android.content.Context
import androidx.room.Dao
import androidx.room.Database
import androidx.room.Entity
import androidx.room.Insert
import androidx.room.OnConflictStrategy
import androidx.room.PrimaryKey
import androidx.room.Query as Sql
import androidx.room.Room
import androidx.room.RoomDatabase
import androidx.room.Transaction
import androidx.room.Upsert
import kotlinx.coroutines.flow.Flow

/** Bilgi eklenmiş dosya. Etiket ve albüm satırları buna bağlıdır; dosyayı yeniden bulmak için yolu, boyu ve tarihi tutulur. */
@Entity
data class Mark(@PrimaryKey val id: Long, val path: String, val size: Long, val taken: Long, val rating: Int = 0, val hidden: Boolean = false)

@Entity(primaryKeys = ["id", "tag"])
data class Tag(val id: Long, val tag: String)

@Entity
data class Album(@PrimaryKey(autoGenerate = true) val aid: Long = 0, val name: String, val made: Long)

@Entity(primaryKeys = ["aid", "id"])
data class InAlbum(val aid: Long, val id: Long, val added: Long)

/** Dosyadan okunmuş kamera adı ve çekim anı (yoksa 0); `stamp` değişince yeniden okunur. */
@Entity
data class Cam(@PrimaryKey val id: Long, val stamp: Long, val camera: String, val taken: Long = 0)

class Stamp(val id: Long, val stamp: Long, val taken: Long)

/** Benzerlik özeti. */
@Entity
class Print(@PrimaryKey val id: Long, val stamp: Long, val w: Int, val h: Int, val hash: Long, val tiny: ByteArray, val sharp: Float, val clip: Float)

@Dao
interface Shelf {
    @Sql("SELECT * FROM Mark") fun marks(): Flow<List<Mark>>
    @Sql("SELECT * FROM Tag") fun tags(): Flow<List<Tag>>
    @Sql("SELECT * FROM Album ORDER BY made DESC") fun albums(): Flow<List<Album>>
    @Sql("SELECT * FROM InAlbum") fun inside(): Flow<List<InAlbum>>
    @Sql("SELECT * FROM Cam") fun cams(): Flow<List<Cam>>
    @Sql("SELECT * FROM Mark") suspend fun allMarks(): List<Mark>
    @Sql("SELECT id, stamp, taken FROM Cam") suspend fun camStamps(): List<Stamp>
    @Sql("SELECT * FROM Print") suspend fun prints(): List<Print>

    @Insert(onConflict = OnConflictStrategy.IGNORE) suspend fun ensure(m: List<Mark>)
    @Sql("UPDATE Mark SET rating = :r WHERE id IN (:ids)") suspend fun rate(ids: List<Long>, r: Int)
    @Sql("UPDATE Mark SET hidden = :h WHERE id IN (:ids)") suspend fun hide(ids: List<Long>, h: Boolean)
    @Insert(onConflict = OnConflictStrategy.IGNORE) suspend fun addTags(t: List<Tag>)
    @Sql("DELETE FROM Tag WHERE tag = :t AND id IN (:ids)") suspend fun dropTag(t: String, ids: List<Long>)
    @Insert suspend fun addAlbum(a: Album): Long
    @Sql("UPDATE Album SET name = :n WHERE aid = :a") suspend fun rename(a: Long, n: String)
    @Sql("DELETE FROM Album WHERE aid = :a") suspend fun dropAlbumRow(a: Long)
    @Sql("DELETE FROM InAlbum WHERE aid = :a") suspend fun emptyAlbum(a: Long)
    @Insert(onConflict = OnConflictStrategy.IGNORE) suspend fun put(v: List<InAlbum>)
    @Sql("DELETE FROM InAlbum WHERE aid = :a AND id IN (:ids)") suspend fun take(a: Long, ids: List<Long>)
    @Upsert suspend fun putCams(v: List<Cam>)
    @Upsert suspend fun putPrints(v: List<Print>)

    @Sql("UPDATE Mark SET id = :b WHERE id = :a") suspend fun moveMark(a: Long, b: Long)
    @Sql("UPDATE Tag SET id = :b WHERE id = :a") suspend fun moveTags(a: Long, b: Long)
    @Sql("UPDATE InAlbum SET id = :b WHERE id = :a") suspend fun moveInside(a: Long, b: Long)
    @Sql("UPDATE Mark SET path = :path, size = :size, taken = :taken WHERE id = :id") suspend fun seen(id: Long, path: String, size: Long, taken: Long)

    @Transaction suspend fun dropAlbum(a: Long) { emptyAlbum(a); dropAlbumRow(a) }

    /** Kimlikler yer değiştirmiş olabilir (a→b, b→a); önce hepsi geçici kimliklere, sonra yerine taşınır. */
    @Transaction suspend fun remap(m: Map<Long, Long>, now: List<Mark>) {
        val far = Long.MIN_VALUE / 2
        var k = 0L
        val step = m.map { (a, b) -> Triple(a, far + k++, b) }
        for ((a, t, _) in step) { moveMark(a, t); moveTags(a, t); moveInside(a, t) }
        for ((_, t, b) in step) { moveMark(t, b); moveTags(t, b); moveInside(t, b) }
        for (n in now) seen(n.id, n.path, n.size, n.taken)
    }
}

@Database(entities = [Mark::class, Tag::class, Album::class, InAlbum::class, Cam::class, Print::class], version = 1, exportSchema = false)
abstract class Base : RoomDatabase() {
    abstract fun shelf(): Shelf
}

fun base(c: Context) = Room.databaseBuilder(c, Base::class.java, "better.db").build()

/** SQLite tek sorguda sınırlı sayıda değer alır; büyük seçimler parçalanır. */
suspend fun List<Long>.inParts(f: suspend (List<Long>) -> Unit) { for (p in chunked(500)) f(p) }
